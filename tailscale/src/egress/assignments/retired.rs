//! Which gate ports may be handed out, and to whom.
//!
//! A launcher started from an earlier assignments file keeps relaying to the ports that file
//! named until its worker restarts, and a launcher records the ports it relays to in its
//! `running` entry ([`super::traffic`]). So a port is kept to the route and gate it had, by role
//! (`socks5`, `http`, `direct_socks5`, `direct_http`), while anything may still send to it:
//!
//! - while the current file gives it to that route and role;
//! - while a running launcher relays to it, however old its file ([`InUse`]);
//! - once the file no longer gives it, as a retired port ([`RetiredPort`]): until at least ten
//!   minutes have passed, no running launcher relays to it, and every worker that used it then,
//!   or was waiting for a restart, has restarted.
//!
//! A port goes back only to the same route in the same role: a route's main gate port that came
//! back as that route's fallback gate would carry a `fail` launcher's traffic straight out while
//! the route is down. Anything else waits.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::WhenDown;
use super::file::AssignmentsFile;
use super::traffic::Running;
use crate::egress::config::{EgressConfig, RouteConfig};

/// How long a retired port is kept from other routes and roles at the least, in seconds.
pub const RETIRE_SECONDS: u64 = 600;

/// Which of a route's gates a port is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The route's own SOCKS5 gate.
    Socks5,
    /// The route's own HTTP gate.
    Http,
    /// The route's fallback SOCKS5 gate, for `on_down: direct`.
    DirectSocks5,
    /// The route's fallback HTTP gate, for `on_down: direct`.
    DirectHttp,
}

impl Role {
    /// The roles of a way out's two ports, SOCKS5 then HTTP.
    pub fn of(on_down: WhenDown) -> [Role; 2] {
        match on_down {
            WhenDown::Fail => [Role::Socks5, Role::Http],
            WhenDown::Direct => [Role::DirectSocks5, Role::DirectHttp],
        }
    }

    /// Its setting in `egress.routes.<route>`.
    pub fn field(self) -> &'static str {
        match self {
            Role::Socks5 => "socks5_port",
            Role::Http => "http_port",
            Role::DirectSocks5 => "direct_socks5_port",
            Role::DirectHttp => "direct_http_port",
        }
    }

    /// The port a route's settings give this role; 0 for none.
    pub fn port_of(self, route: &RouteConfig) -> u16 {
        match self {
            Role::Socks5 => route.socks5_port,
            Role::Http => route.http_port,
            Role::DirectSocks5 => route.direct_socks5_port,
            Role::DirectHttp => route.direct_http_port,
        }
    }

    pub const ALL: [Role; 4] = [
        Role::Socks5,
        Role::Http,
        Role::DirectSocks5,
        Role::DirectHttp,
    ];
}

/// A gate port taken from a route while launchers started from an earlier file may still use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetiredPort {
    pub port: u16,
    /// The route the earlier file gave it to.
    pub route: String,
    /// Which of that route's gates it was. Left out by a file from before roles were written,
    /// which keeps it from every gate, the route's own included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// Unix seconds when it was retired.
    pub since: u64,
    /// The workers assigned to that route then, and those waiting for a restart: the port stays
    /// retired until each has restarted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workers: Vec<String>,
}

/// A gate port a running launcher relays to, with the route and role it took it for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    pub port: u16,
    pub route: String,
    pub role: Role,
}

/// The ports the running launchers relay to.
pub fn in_use(running: &[(String, Running)]) -> Vec<InUse> {
    running
        .iter()
        .flat_map(|(_, run)| {
            run.ports
                .iter()
                .zip(Role::of(run.on_down))
                .filter(|(port, _)| **port != 0)
                .map(|(port, role)| InUse {
                    port: *port,
                    route: run.route.clone(),
                    role,
                })
        })
        .collect()
}

/// What keeps a port from other routes and roles besides the file itself: the workers whose
/// restart is pending, and the ports running launchers relay to.
#[derive(Debug, Clone, Copy)]
pub struct Holders<'a> {
    pub pending: &'a [String],
    pub in_use: &'a [InUse],
}

impl RetiredPort {
    /// Whether it is still kept at `now`.
    pub fn active(&self, now: u64, holders: Holders) -> bool {
        now.saturating_sub(self.since) < RETIRE_SECONDS
            || self.workers.iter().any(|w| holders.pending.contains(w))
            || holders.in_use.iter().any(|u| u.port == self.port)
    }

    /// Whether `route` may take it in `role` now: only the route and role it came from.
    fn returns_to(&self, route: &str, role: Role) -> bool {
        self.route == route && self.role == Some(role)
    }
}

impl AssignmentsFile {
    /// Every gate port the file gives a route (its own gates, and its fallback gates when they
    /// are written), with the route and the role.
    pub fn ports(&self) -> Vec<(u16, &str, Role)> {
        let mut ports = Vec::new();
        for (name, route) in &self.routes {
            let fallback = route.direct.map(|d| {
                [
                    (d.socks5_port, Role::DirectSocks5),
                    (d.http_port, Role::DirectHttp),
                ]
            });
            for (port, role) in [
                (route.socks5_port, Role::Socks5),
                (route.http_port, Role::Http),
            ]
            .into_iter()
            .chain(fallback.into_iter().flatten())
            .filter(|(p, _)| *p != 0)
            {
                ports.push((port, name.as_str(), role));
            }
        }
        ports
    }

    /// The retired ports to write into `self`, the file replacing `before`: those of `before`
    /// still active, and every port `before` gave a route in a role that `self` no longer gives
    /// it in that role, retired at `now` with the workers `before` assigned to that route and
    /// those still waiting for a restart. A port given back to its own route and role is no
    /// longer retired.
    pub fn retire_from(
        &self,
        before: &AssignmentsFile,
        now: u64,
        holders: Holders,
    ) -> Vec<RetiredPort> {
        let kept = self.ports();
        let holds = |port: u16, route: &str, role: Option<Role>| {
            kept.iter()
                .any(|(p, r, ro)| *p == port && *r == route && Some(*ro) == role)
        };
        let mut retired: Vec<RetiredPort> = before
            .retired_ports
            .iter()
            .filter(|r| r.active(now, holders) && !holds(r.port, &r.route, r.role))
            .cloned()
            .collect();
        for (port, route, role) in before.ports() {
            let already = retired
                .iter()
                .any(|r| r.port == port && r.route == route && r.role == Some(role));
            if holds(port, route, Some(role)) || already {
                continue;
            }
            let mut workers: BTreeSet<String> = before
                .assignments
                .iter()
                .filter(|(_, a)| a.route == route)
                .map(|(worker, _)| worker.clone())
                .collect();
            workers.extend(holders.pending.iter().cloned());
            retired.push(RetiredPort {
                port,
                route: route.to_string(),
                role: Some(role),
                since: now,
                workers: workers.into_iter().collect(),
            });
        }
        retired.sort_by_key(|r| (r.port, r.role));
        retired
    }

    /// The ports `route` may not be given in `role` now: every port the file gives another
    /// route or role, every retired port still active that came from another route or role, and
    /// every port a running launcher relays to for another route or role.
    pub fn reserved_ports(
        &self,
        route: &str,
        role: Role,
        now: u64,
        holders: Holders,
    ) -> BTreeSet<u16> {
        let other = |r: &str, ro: Role| r != route || ro != role;
        self.ports()
            .into_iter()
            .filter(|(_, r, ro)| other(r, *ro))
            .map(|(port, _, _)| port)
            .chain(
                self.retired_ports
                    .iter()
                    .filter(|r| !r.returns_to(route, role) && r.active(now, holders))
                    .map(|r| r.port),
            )
            .chain(
                holders
                    .in_use
                    .iter()
                    .filter(|u| other(&u.route, u.role))
                    .map(|u| u.port),
            )
            .collect()
    }

    /// Why the file before this one could not be read, if that was less than
    /// [`RETIRE_SECONDS`] before `now`: until then which ports launchers may still use is not
    /// known, and no port is handed out.
    pub fn unknown_previous(&self, now: u64) -> Option<String> {
        let since = self
            .previous_unknown_since
            .filter(|since| now.saturating_sub(*since) < RETIRE_SECONDS)?;
        Some(format!(
            "the assignments file this worker replaced at {since} could not be read, so which gate ports launchers started from it may still use is not known; no port is handed out until {}",
            since + RETIRE_SECONDS
        ))
    }

    /// The routes in `config` that may not run yet, each with why: one of its ports is kept for
    /// another route or role ([`AssignmentsFile::reserved_ports`]), as only a change made around
    /// `routes::set` and `assignments::set` can do. Such a route is held back whole, not
    /// failed: the settings load, and the route runs once its ports are free or changed.
    pub fn held_back(
        &self,
        config: &EgressConfig,
        now: u64,
        holders: Holders,
    ) -> BTreeMap<String, String> {
        let mut held = BTreeMap::new();
        for (name, route) in &config.routes {
            for role in Role::ALL {
                let port = role.port_of(route);
                if port != 0
                    && self
                        .reserved_ports(name, role, now, holders)
                        .contains(&port)
                {
                    held.insert(
                        name.clone(),
                        format!(
                            "egress.routes.{name}.{} {port} is still kept for another route or gate (a launcher started earlier may still relay to it); the route is held back until it is free or its port changes",
                            role.field()
                        ),
                    );
                    break;
                }
            }
        }
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::assignments::Assignment;
    use std::path::PathBuf;

    const NOBODY: Holders = Holders {
        pending: &[],
        in_use: &[],
    };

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
    fn a_port_a_route_lets_go_of_stays_retired_until_its_workers_restarted_and_ten_minutes_passed()
    {
        let before = from(&settings());
        let mut config = settings();
        config.routes.get_mut("home").unwrap().socks5_port = 1060;
        let after = from(&config);
        let pending = ["fetcher".to_string()];
        let waiting = Holders {
            pending: &pending,
            in_use: &[],
        };
        let retired = after.retire_from(&before, 1_000, waiting);
        assert_eq!(
            retired,
            vec![RetiredPort {
                port: 1055,
                route: "home".into(),
                role: Some(Role::Socks5),
                since: 1_000,
                workers: vec!["fetcher".into(), "mailer".into(), "scraper".into()],
            }]
        );
        let mut after = after;
        after.retired_ports = retired;
        // Kept from every other route, and from the route's other gates; not from its own.
        let reserved = after.reserved_ports("away", Role::Socks5, 1_000, NOBODY);
        assert!(
            reserved.contains(&1055) && reserved.contains(&1060),
            "{reserved:?}"
        );
        assert!(
            after
                .reserved_ports("home", Role::DirectSocks5, 1_000, NOBODY)
                .contains(&1055),
            "not as the same route's fallback gate"
        );
        assert!(
            !after
                .reserved_ports("home", Role::Socks5, 1_000, NOBODY)
                .contains(&1055)
        );
        // Ten minutes on, with a worker still waiting for its restart: still retired.
        let later = 1_000 + RETIRE_SECONDS;
        let scraper = ["scraper".to_string()];
        let restarting = Holders {
            pending: &scraper,
            in_use: &[],
        };
        assert!(
            after
                .reserved_ports("away", Role::Socks5, later, restarting)
                .contains(&1055)
        );
        // Ten minutes on, and a launcher still relays to it, whatever its file: still retired.
        let relaying = [InUse {
            port: 1055,
            route: "home".into(),
            role: Role::Socks5,
        }];
        let running = Holders {
            pending: &[],
            in_use: &relaying,
        };
        assert!(
            after
                .reserved_ports("away", Role::Socks5, later, running)
                .contains(&1055)
        );
        // Ten minutes on, every worker restarted and nothing relaying: free.
        assert!(
            !after
                .reserved_ports("away", Role::Socks5, later, NOBODY)
                .contains(&1055)
        );
        // A later file carries what is still active and drops what is not.
        let next = after.clone();
        assert_eq!(next.retire_from(&after, 1_100, NOBODY).len(), 1);
        assert!(next.retire_from(&after, later, NOBODY).is_empty());
        // Given back to its route and role: no longer retired (and the port it moved to is, in
        // turn).
        let back = from(&settings());
        let ports: Vec<u16> = back
            .retire_from(&after, 1_100, NOBODY)
            .iter()
            .map(|r| r.port)
            .collect();
        assert_eq!(ports, [1060]);
        // Written only while there is something retired.
        let text = serde_json::to_value(&back).unwrap();
        assert!(text.get("retired_ports").is_none());
    }

    #[test]
    fn a_port_moved_to_another_gate_of_the_same_route_is_retired_from_the_old_one() {
        let before = from(&settings());
        // The route's main SOCKS5 port becomes its fallback SOCKS5 port.
        let mut config = settings();
        let home = config.routes.get_mut("home").unwrap();
        (home.socks5_port, home.direct_socks5_port) = (1060, 1055);
        let mut after = from(&config);
        after.retired_ports = after.retire_from(&before, 1_000, NOBODY);
        let roles: Vec<(u16, Option<Role>)> = after
            .retired_ports
            .iter()
            .map(|r| (r.port, r.role))
            .collect();
        assert_eq!(
            roles,
            [(1055, Some(Role::Socks5)), (1057, Some(Role::DirectSocks5))]
        );
        // And a load holds the route back while it is.
        let held = after.held_back(&config, 1_000, NOBODY);
        assert!(
            held["home"].starts_with("egress.routes.home.direct_socks5_port 1055 is still kept"),
            "{held:?}"
        );
        assert!(
            after
                .held_back(&config, 1_000 + RETIRE_SECONDS, NOBODY)
                .is_empty()
        );
    }

    #[test]
    fn a_retired_port_without_a_role_is_kept_from_every_gate() {
        let mut file = from(&settings());
        file.retired_ports = vec![RetiredPort {
            port: 1070,
            route: "home".into(),
            role: None,
            since: 1_000,
            workers: Vec::new(),
        }];
        for role in Role::ALL {
            assert!(
                file.reserved_ports("home", role, 1_000, NOBODY)
                    .contains(&1070)
            );
        }
    }

    #[test]
    fn running_launchers_keep_their_ports_for_their_route_and_role() {
        let running = Running {
            route: "home".into(),
            on_down: WhenDown::Direct,
            since: 1,
            ports: vec![2057, 2058],
            pid: None,
        };
        let used = in_use(&[("scraper".into(), running)]);
        assert_eq!(
            used,
            [
                InUse {
                    port: 2057,
                    route: "home".into(),
                    role: Role::DirectSocks5
                },
                InUse {
                    port: 2058,
                    route: "home".into(),
                    role: Role::DirectHttp
                },
            ]
        );
        let file = AssignmentsFile::default();
        let holders = Holders {
            pending: &[],
            in_use: &used,
        };
        assert!(
            !file
                .reserved_ports("home", Role::DirectSocks5, 0, holders)
                .contains(&2057)
        );
        assert!(
            file.reserved_ports("home", Role::Socks5, 0, holders)
                .contains(&2057)
        );
    }

    #[test]
    fn a_file_that_replaced_an_unreadable_one_says_so_for_ten_minutes() {
        let mut file = from(&settings());
        assert_eq!(file.unknown_previous(1_000), None);
        file.previous_unknown_since = Some(1_000);
        assert!(
            file.unknown_previous(1_000 + RETIRE_SECONDS - 1)
                .unwrap()
                .contains("no port is handed out until 1600")
        );
        assert_eq!(file.unknown_previous(1_000 + RETIRE_SECONDS), None);
    }
}
