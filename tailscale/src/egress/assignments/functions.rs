//! `tailscale::egress::assignments::*`: which route each worker's traffic leaves through, as a
//! person manages it in iii. Like the routes, an assignment is a setting of this worker,
//! written into its own settings entry; the worker picks the change up, rewrites the launcher's
//! file and restarts the worker it moved.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::clock::ClampedTime;
use super::retired::Role;
use super::traffic::{self, Running, Traffic};
use super::{Assignment, WhenDown, problem, refuse_routed_caller};
use crate::egress::Egress;
use crate::egress::routes::{FIRST_PROXY_PORT, free_from, proxy_ports_of, store_settings, stored};

pub const LIST_ID: &str = "tailscale::egress::assignments::list";
pub const SET_ID: &str = "tailscale::egress::assignments::set";
pub const REMOVE_ID: &str = "tailscale::egress::assignments::remove";

pub const LIST_DESC: &str = "Which egress route each assigned worker's traffic leaves through, with what it does while the route is down, the destinations it reaches directly, the route's state, why an assignment cannot be followed (`error`), whether its restart is still pending, and its proxy traffic; the workers that must never be routed, with why; and unassigned workers whose launcher refused to start them (`refused`), with why. A worker not listed leaves straight from the host.";
pub const SET_DESC: &str = "Send a worker's traffic out through an egress route: it is restarted inside a network namespace that reaches only the engine and the route's proxies. `on_down`: `fail` (default; nothing leaves while the route is down) or `direct` (straight from the host, to public addresses only, while it is down). `allow_direct`: up to 32 exact `host:port` destinations the worker reaches straight from the host instead (private addresses allowed). Refused for this worker, for one listed as unroutable, and for a route that does not exist.";
pub const REMOVE_DESC: &str = "Take a worker's egress assignment out: it is restarted and its traffic leaves straight from the host again.";

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListAssignmentsInput {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListAssignmentsOutput {
    /// Every assigned worker, in name order. A worker not listed is not routed.
    pub assignments: Vec<AssignmentEntry>,
    /// Workers that must never be routed, in name order.
    pub unroutable: Vec<UnroutableEntry>,
    /// Workers with no assignment whose last launcher refused to start them, with why, in name
    /// order: one whose assignments file was there and could not be read (damaged, a symlink,
    /// another owner's, not 0600), or that later lost its assignment. The worker is not
    /// running. The tailscale worker asks Compose to restart it once, when the file on disk is
    /// one a launcher reads, has changed since the refusal, and would let that launcher start
    /// it; a restart that fails three times is given up until the file changes again or the
    /// tailscale worker starts again. An assigned worker's refusal is its assignment's `error`
    /// instead.
    pub refused: Vec<RefusedEntry>,
    /// Times in the assignments file that this worker only ever writes in the past, found more
    /// than 60 s in the future and read as now (planted, or written before the clock was set
    /// back): `field` (`written_at`, `previous_unknown_since` or `retired_ports.since`), `entry`
    /// (`<route>/<role>/<port>` for a retired port, else null), `value` as written and
    /// `read_as`, both Unix seconds. Empty when every time is in the past.
    pub clamped: Vec<ClampedTime>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RefusedEntry {
    /// Worker name.
    pub worker: String,
    /// Why its launcher refused to start it.
    pub error: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AssignmentEntry {
    /// Worker name (its Compose container key).
    pub worker: String,
    /// The egress route its traffic leaves through.
    pub route: String,
    /// What its traffic does while the route is down: `fail` or `direct`.
    pub on_down: WhenDown,
    /// Destinations it reaches straight from the host, each `host:port`.
    pub allow_direct: Vec<String>,
    /// The route exists in this worker's settings.
    pub route_exists: bool,
    /// The route's state: `up`, `down`, or `starting` before the worker has read it; null when
    /// the route does not exist.
    pub state: Option<RouteStatus>,
    /// Why the assignment cannot be followed (its route was removed, the worker became
    /// unroutable), or why its last launcher refused to start it (its run line says
    /// `--unrouted`, which runs it without its route: the error names `--unrouted`; or the file
    /// did not record the routes' state folder the launcher found, within its wait), which stays
    /// until a launcher starts the worker; the launcher refuses to start the worker while it
    /// says so. Null when it can.
    pub error: Option<String>,
    /// Its way out changed and Compose has not restarted it yet: it still runs the old way. The
    /// restart is tried again on every pass.
    pub restart_pending: bool,
    /// What its proxies carried since it last started, as its launcher counted it; null when
    /// there is no count (not started since it was assigned, or not routed).
    pub traffic: Option<Traffic>,
    /// The way out its running launcher actually applied (`route`, `on_down`, `since` when it
    /// started, the gate `ports` it relays to and its launcher's host `pid`), as the launcher
    /// wrote it; null while no launcher runs it routed. When it differs from `route` and
    /// `on_down` above, the worker still runs the old way: a restart is pending, or the worker
    /// was started otherwise. `stale` is true when the launcher's pid is gone: it was killed
    /// outright (or the host stopped) and never cleared this. This worker only reports it.
    pub running: Option<RunningEntry>,
}

/// What a worker's launcher applied, and whether that launcher is still there.
#[derive(Debug, Serialize, JsonSchema)]
pub struct RunningEntry {
    #[serde(flatten)]
    pub applied: Running,
    /// Its launcher's pid runs nothing now: it was killed without clearing this, and the worker
    /// is not running routed this way.
    pub stale: bool,
}

/// A route's state, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RouteStatus {
    /// Traffic through the route leaves at its exit node now.
    Up,
    /// The route is down; `tailscale::egress::status` says why.
    Down,
    /// The worker has not read the route yet.
    Starting,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UnroutableEntry {
    /// Worker name.
    pub worker: String,
    /// Why it must never be routed.
    pub reason: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AssignInput {
    /// Worker name, as Compose keys its container (`III_WORKER_NAME`).
    pub worker: String,
    /// Egress route name.
    pub route: String,
    /// `fail` (default) or `direct`; left out: the worker's own, else `fail`.
    #[serde(default)]
    pub on_down: Option<WhenDown>,
    /// Exact `host:port` destinations the worker reaches straight from the host, at most 32;
    /// left out: the worker's own, else none.
    #[serde(default)]
    pub allow_direct: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UnassignInput {
    /// Worker name.
    pub worker: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UnassignOutput {
    /// Worker name.
    pub worker: String,
    /// The assignment is out of the worker's settings.
    pub removed: bool,
}

fn entry(egress: &Egress, worker: &str, assignment: &Assignment) -> AssignmentEntry {
    let settings = egress.settings();
    let exists = settings.egress.routes.contains_key(&assignment.route);
    let state = exists.then(|| match egress.state(&assignment.route) {
        Some(state) if state.up => RouteStatus::Up,
        Some(_) => RouteStatus::Down,
        None => RouteStatus::Starting,
    });
    AssignmentEntry {
        worker: worker.to_string(),
        route: assignment.route.clone(),
        on_down: assignment.on_down,
        allow_direct: assignment.allow_direct.clone(),
        route_exists: exists,
        state,
        error: problem(&settings.egress, worker, assignment)
            .or_else(|| {
                egress.held_back(&assignment.route).map(|why| {
                    format!(
                        "egress.assignments.{worker}: egress route `{}` is held back: {why}",
                        assignment.route
                    )
                })
            })
            .or_else(|| {
                traffic::refusal(egress.assignments_file(), worker).map(|why| {
                    format!("egress.assignments.{worker}: its launcher refused it: {why}")
                })
            }),
        restart_pending: egress.pending_restarts().iter().any(|w| w == worker),
        traffic: traffic::read(egress.assignments_file(), worker),
        running: traffic::running(egress.assignments_file(), worker).map(|applied| RunningEntry {
            stale: applied.stale(),
            applied,
        }),
    }
}

pub fn list(egress: &Egress, _: ListAssignmentsInput) -> ListAssignmentsOutput {
    let settings = egress.settings();
    ListAssignmentsOutput {
        assignments: settings
            .egress
            .assignments
            .iter()
            .map(|(worker, assignment)| entry(egress, worker, assignment))
            .collect(),
        unroutable: settings
            .egress
            .unroutable
            .iter()
            .map(|(worker, reason)| UnroutableEntry {
                worker: worker.clone(),
                reason: reason.clone(),
            })
            .collect(),
        clamped: egress.clamped_times(),
        refused: traffic::all_refused(egress.assignments_file())
            .into_iter()
            .filter(|(worker, _)| !settings.egress.assignments.contains_key(worker))
            .map(|(worker, error)| RefusedEntry { worker, error })
            .collect(),
    }
}

pub async fn set(egress: &Egress, input: AssignInput) -> Result<AssignmentEntry, String> {
    let worker = input.worker.trim().to_string();
    let settings = egress.settings();
    let caller = refuse_routed_caller(&settings.egress)?;
    let own = settings.egress.assignments.get(&worker);
    let assignment = Assignment {
        route: input.route.trim().to_string(),
        on_down: input
            .on_down
            .or_else(|| own.map(|a| a.on_down))
            .unwrap_or_default(),
        allow_direct: input
            .allow_direct
            .map(|entries| entries.iter().map(|e| e.trim().to_string()).collect())
            .or_else(|| own.map(|a| a.allow_direct.clone()))
            .unwrap_or_default(),
    };
    let mut next = settings.clone();
    next.egress
        .assignments
        .insert(worker.clone(), assignment.clone());
    // A route used with `direct` gets its fallback gates' ports the first time.
    let mut fallback = None;
    if assignment.on_down == WhenDown::Direct
        && let Some(route) = next.egress.routes.get(&assignment.route)
        && (route.direct_socks5_port == 0 || route.direct_http_port == 0)
    {
        let mut taken: HashSet<u16> = next
            .egress
            .routes
            .values()
            .flat_map(proxy_ports_of)
            .collect();
        // Each fallback gate is given a port no launcher may still relay to for another route
        // or gate, this route's own gates included.
        let mut pick = |current: u16, role: Role| -> Result<u16, String> {
            if current != 0 {
                return Ok(current);
            }
            let reserved = egress
                .reserved_ports(&assignment.route, role)
                .map_err(|error| format!("unavailable: {error}; nothing was changed"))?;
            let port = free_from(FIRST_PROXY_PORT, &taken.union(&reserved).copied().collect());
            taken.insert(port);
            Ok(port)
        };
        let ports = (
            pick(route.direct_socks5_port, Role::DirectSocks5)?,
            pick(route.direct_http_port, Role::DirectHttp)?,
        );
        let route = next
            .egress
            .routes
            .get_mut(&assignment.route)
            .expect("found above");
        (route.direct_socks5_port, route.direct_http_port) = ports;
        fallback = Some(ports);
    }
    next.validate()
        .and_then(|()| match problem(&next.egress, &worker, &assignment) {
            Some(reason) => Err(reason),
            None => Ok(()),
        })
        .map_err(|reason| format!("invalid_request: {reason}; nothing was changed"))?;
    let mut value = stored(egress).await?;
    value["egress"]["assignments"][&worker] =
        serde_json::to_value(&assignment).expect("an assignment serializes");
    if let Some((socks5, http)) = fallback {
        let route = &mut value["egress"]["routes"][&assignment.route];
        route["direct_socks5_port"] = json!(socks5);
        route["direct_http_port"] = json!(http);
    }
    store_settings(egress, value).await?;
    egress.note_caller(&worker, caller, Some(assignment.clone()));
    Ok(entry(egress, &worker, &assignment))
}

pub async fn remove(egress: &Egress, input: UnassignInput) -> Result<UnassignOutput, String> {
    let worker = input.worker.trim().to_string();
    let caller = refuse_routed_caller(&egress.settings().egress)?;
    if !egress.settings().egress.assignments.contains_key(&worker) {
        return Err(format!(
            "unknown_assignment: `{worker}` has no egress assignment; it is not routed"
        ));
    }
    let mut value = stored(egress).await?;
    if let Some(assignments) = value["egress"]["assignments"].as_object_mut() {
        assignments.remove(&worker);
    }
    store_settings(egress, value).await?;
    egress.note_caller(&worker, caller, None);
    Ok(UnassignOutput {
        worker,
        removed: true,
    })
}
