//! `tailscale::egress::status`, `tailscale::egress::verify` and the
//! `tailscale::egress::on-changed` event.

use std::sync::Arc;

use iii_sdk::errors::Error;
use iii_sdk::{CallAction, CallRequest, IIIClient, RegisterFunction};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::exit_address::{self, Expected, ExpectedBy};
use super::mint::{self, KeysListInput, KeysListOutput};
use super::routes::{
    self, ChooseInput, ListInput, ListOutput, RemoveInput, RemoveOutput, RouteSummary, SetInput,
};
use super::{Egress, Emit, RouteState};
use crate::functions::{FunctionSpec, spec};

pub const STATUS_ID: &str = "tailscale::egress::status";
pub const VERIFY_ID: &str = "tailscale::egress::verify";
pub const ON_CHANGED_ID: &str = "tailscale::egress::on-changed";
pub const USE_ID: &str = "tailscale::egress::use";
pub const KEYS_LIST_ID: &str = "tailscale::egress::keys::list";
pub const EXIT_NODES_ID: &str = "tailscale::egress::exit-nodes::list";

const STATUS_DESC: &str = "Whether an egress route is up: its own userspace node runs, its exit node is in use and online. Returns the route's proxy (socks5h on loopback), which forwards only while the route is up and refuses otherwise, so traffic never leaves directly. Call it before sending through the route; when `up` is false, `reason` says why.";
const VERIFY_DESC: &str = "Fetch the check page through an egress route and report the public address it saw, so a caller knows its traffic leaves at the exit node. The address must be one of the route's `expect_addresses`, or, when that list is empty, a public endpoint the route's own node sees for its exit node; `expected_by` says which. `ok` is false when the route is down, the fetch fails, the address matches neither, or nothing can prove it (an empty list never passes on its own).";
const USE_DESC: &str = "Send an egress route through one of its exit nodes by hand, whatever its order says, for hold_minutes (default 60); exit_node null hands the route back to its settings. The address the route's traffic leaves from changes; while that node is down the route stays down.";
const KEYS_LIST_DESC: &str = "The auth keys this worker made for its egress routes' nodes, with their tags as the tailnet reports them and whether each carries only its route's tag. Never a key's value. For a check that no key is wider than its route's tag.";
const EXIT_NODES_DESC: &str = "The exit nodes an egress route's own node sees, from its own daemon: on the route's own tailnet, with whether each is online and which one the route uses. Empty, with why, while the route's node is not running.";
const ON_CHANGED_DESC: &str = "Called with an egress route's state whenever it changes (up or down, exit node, reason). Observe it; only this worker calls it.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RouteInput {
    /// Route name, as in the worker's `egress.routes` settings.
    pub route: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UseInput {
    /// Route name.
    pub route: String,
    /// One of the route's exit nodes; null hands the route back to its settings.
    #[serde(default)]
    pub exit_node: Option<String>,
    /// How long the choice holds, in minutes (1 to 10080).
    #[serde(default)]
    pub hold_minutes: Option<u64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ExitNodesOutput {
    /// Route name.
    pub route: String,
    /// Peers of the route's node that offer themselves as exit nodes.
    pub exit_nodes: Vec<super::RouteExitNode>,
    /// Why the list is empty because the route's node could not be read.
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct VerifyOutput {
    /// Traffic through the route reached the check page from an address that proves it left at
    /// the exit node.
    pub ok: bool,
    /// Route name.
    pub route: String,
    /// The public address the check page saw.
    pub address_seen: Option<String>,
    /// The exit node the route uses.
    pub exit_node: String,
    /// What the seen address was held against: `list` (the route's `expect_addresses`) or
    /// `tailnet` (the exit node's public endpoints, as the route's own node sees them); null
    /// when no address was seen or nothing could prove it.
    pub expected_by: Option<ExpectedBy>,
    /// Why `ok` is false.
    pub reason: Option<String>,
}

pub fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<RouteInput, RouteState>(STATUS_ID, STATUS_DESC),
        spec::<RouteInput, VerifyOutput>(VERIFY_ID, VERIFY_DESC),
        spec::<UseInput, RouteState>(USE_ID, USE_DESC),
        spec::<ListInput, ListOutput>(routes::LIST_ID, routes::LIST_DESC),
        spec::<SetInput, RouteSummary>(routes::SET_ID, routes::SET_DESC),
        spec::<RemoveInput, RemoveOutput>(routes::REMOVE_ID, routes::REMOVE_DESC),
        spec::<ChooseInput, RouteSummary>(routes::CHOOSE_ID, routes::CHOOSE_DESC),
        spec::<KeysListInput, KeysListOutput>(KEYS_LIST_ID, KEYS_LIST_DESC),
        spec::<RouteInput, ExitNodesOutput>(EXIT_NODES_ID, EXIT_NODES_DESC),
    ]
}

/// The emitter for `tailscale::egress::on-changed`: a fire-and-forget call, skipped while nobody observes.
pub fn register_event(iii: &IIIClient) -> Emit {
    let function = iii.register_function(
        ON_CHANGED_ID,
        RegisterFunction::new(|event: serde_json::Value| Ok::<_, Error>(event))
            .description(ON_CHANGED_DESC)
            .request_format(
                serde_json::to_value(schemars::schema_for!(RouteState)).unwrap_or_default(),
            )
            .response_format(
                serde_json::to_value(schemars::schema_for!(RouteState)).unwrap_or_default(),
            )
            .private(),
    );
    let iii = iii.clone();
    Arc::new(move |state: RouteState| {
        if !function.is_observed() {
            return;
        }
        let iii = iii.clone();
        tokio::spawn(async move {
            let request = CallRequest {
                function_id: ON_CHANGED_ID.to_string(),
                payload: serde_json::to_value(&state).unwrap_or_default(),
                action: Some(CallAction::Void),
                timeout_ms: None,
            };
            if let Err(error) = iii.call(request).await {
                tracing::warn!(%error, "egress change not emitted");
            }
        });
    })
}

pub fn register(iii: &IIIClient, egress: &Arc<Egress>) {
    let shared = egress.clone();
    iii.register_function(
        STATUS_ID,
        RegisterFunction::new_async(move |input: RouteInput| {
            let egress = shared.clone();
            async move { status(&egress, input).map_err(Error::Handler) }
        })
        .description(STATUS_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        USE_ID,
        RegisterFunction::new_async(move |input: UseInput| {
            let egress = shared.clone();
            async move { use_exit_node(&egress, input).await.map_err(Error::Handler) }
        })
        .description(USE_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        routes::LIST_ID,
        RegisterFunction::new_async(move |input: ListInput| {
            let egress = shared.clone();
            async move { Ok::<_, Error>(routes::list(&egress, input)) }
        })
        .description(routes::LIST_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        routes::SET_ID,
        RegisterFunction::new_async(move |input: SetInput| {
            let egress = shared.clone();
            async move { routes::set(&egress, input).await.map_err(Error::Handler) }
        })
        .description(routes::SET_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        routes::REMOVE_ID,
        RegisterFunction::new_async(move |input: RemoveInput| {
            let egress = shared.clone();
            async move { routes::remove(&egress, input).await.map_err(Error::Handler) }
        })
        .description(routes::REMOVE_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        routes::CHOOSE_ID,
        RegisterFunction::new_async(move |input: ChooseInput| {
            let egress = shared.clone();
            async move {
                page_only(iii_sdk::current_invocation().as_ref(), routes::CHOOSE_ID)
                    .map_err(Error::Handler)?;
                routes::choose(&egress, input).await.map_err(Error::Handler)
            }
        })
        .description(routes::CHOOSE_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        KEYS_LIST_ID,
        RegisterFunction::new_async(move |input: KeysListInput| {
            let egress = shared.clone();
            async move { Ok::<_, Error>(mint::list(&egress, input).await) }
        })
        .description(KEYS_LIST_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        EXIT_NODES_ID,
        RegisterFunction::new_async(move |input: RouteInput| {
            let egress = shared.clone();
            async move { exit_nodes(&egress, input).await.map_err(Error::Handler) }
        })
        .description(EXIT_NODES_DESC),
    );
    let shared = egress.clone();
    iii.register_function(
        VERIFY_ID,
        RegisterFunction::new_async(move |input: RouteInput| {
            let egress = shared.clone();
            async move { verify(&egress, input).await.map_err(Error::Handler) }
        })
        .description(VERIFY_DESC),
    );
}

/// The name iii's console connects a tab under: `browser:` and a random part.
const CONSOLE_PREFIX: &str = "browser:";

/// Refuses a call unless the engine names its caller as this worker or a console tab (the
/// worker's page): another worker, an agent's session and `iii call` are refused, and so is a
/// call the engine names no caller for. Every page in a console tab calls under the tab's one
/// `browser:` name, so another worker's page passes too; the engine has no marking that tells a
/// worker's own page apart.
pub fn page_only(
    invocation: Option<&iii_sdk::InvocationCtx>,
    function_id: &str,
) -> Result<(), String> {
    let caller = invocation
        .and_then(|ctx| ctx.caller.as_ref())
        .and_then(|caller| caller.worker_name.as_deref())
        .filter(|name| !name.is_empty());
    match caller {
        Some(name) if name == crate::api::WORKER_NAME || name.starts_with(CONSOLE_PREFIX) => Ok(()),
        Some(name) => Err(format!(
            "denied: {function_id} is called by the Tailscale page only, not by {name}"
        )),
        None => Err(format!(
            "denied: {function_id} is called by the Tailscale page only, and the engine names no caller"
        )),
    }
}

pub async fn use_exit_node(egress: &Egress, input: UseInput) -> Result<RouteState, String> {
    known(egress, &input.route)?;
    let hold = input.hold_minutes.unwrap_or(60);
    if !(1..=10_080).contains(&hold) {
        return Err("invalid_request: hold_minutes is 1 to 10080".to_string());
    }
    let choice = input.exit_node.map(|node| {
        (
            node,
            std::time::Instant::now() + std::time::Duration::from_secs(hold * 60),
        )
    });
    egress.set_by_hand(&input.route, choice).await?;
    egress.tick().await;
    status(egress, RouteInput { route: input.route })
}

fn known(egress: &Egress, route: &str) -> Result<(), String> {
    let settings = egress.settings();
    if settings.egress.routes.contains_key(route) {
        return Ok(());
    }
    let names: Vec<&str> = settings.egress.routes.keys().map(String::as_str).collect();
    Err(format!(
        "unknown_route: no egress route `{route}`; configured: {}",
        if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        }
    ))
}

pub async fn exit_nodes(egress: &Egress, input: RouteInput) -> Result<ExitNodesOutput, String> {
    known(egress, &input.route)?;
    let (exit_nodes, reason) = match egress.route_exit_nodes(&input.route).await {
        Ok(nodes) => (nodes, None),
        Err(reason) => (Vec::new(), Some(reason)),
    };
    Ok(ExitNodesOutput {
        route: input.route,
        exit_nodes,
        reason,
    })
}

pub fn status(egress: &Egress, input: RouteInput) -> Result<RouteState, String> {
    known(egress, &input.route)?;
    egress.state(&input.route).ok_or_else(|| {
        format!(
            "starting: route `{}` has not been read yet; ask again in a few seconds",
            input.route
        )
    })
}

pub async fn verify(egress: &Egress, input: RouteInput) -> Result<VerifyOutput, String> {
    let state = status(
        egress,
        RouteInput {
            route: input.route.clone(),
        },
    )?;
    let settings = egress.settings();
    let route = settings
        .egress
        .routes
        .get(&input.route)
        .cloned()
        .unwrap_or_default();
    let fail = |reason: String| VerifyOutput {
        ok: false,
        route: input.route.clone(),
        address_seen: None,
        expected_by: None,
        exit_node: state.exit_node.name.clone(),
        reason: Some(reason),
    };
    if !state.up {
        return Ok(fail(
            state
                .reason
                .clone()
                .unwrap_or_else(|| "the route is down".into()),
        ));
    }
    if settings.egress.check_url.is_empty() {
        return Ok(fail("egress.check_url is empty".into()));
    }
    let snapshot = || {
        let gates = egress.gates.lock().unwrap();
        let bound = gates.get(&input.route)?;
        (bound.config == route && bound.gate.is_open())
            .then(|| (bound.gate.clone(), bound.gate.epoch()))
    };
    let Some((gate, epoch)) = snapshot() else {
        return Ok(fail("the route changed before verification".into()));
    };
    let client = egress.client_for(route.socks5_port)?;
    let answer = match client.get(&settings.egress.check_url).send().await {
        Ok(answer) if answer.status().is_success() => answer.text().await.unwrap_or_default(),
        Ok(answer) => return Ok(fail(format!("the check page answered {}", answer.status()))),
        Err(error) => {
            return Ok(fail(format!(
                "the check page did not answer through the route: {}",
                error.without_url()
            )));
        }
    };
    let Ok(address) = answer.trim().parse::<std::net::IpAddr>() else {
        return Ok(fail("the check page did not return an IP address".into()));
    };
    let seen = address.to_string();
    let expected = if route.expect_addresses.is_empty() {
        Expected::Tailnet(
            egress
                .exit_endpoints(&input.route, &state.exit_node.name)
                .await,
        )
    } else {
        Expected::List(route.expect_addresses.clone())
    };
    if !snapshot().is_some_and(|(current, now)| Arc::ptr_eq(&gate, &current) && epoch == now)
        || !egress
            .state(&input.route)
            .is_some_and(|now| now.up && now.exit_node == state.exit_node)
    {
        return Ok(fail("the route changed during verification".into()));
    }
    let verdict = exit_address::judge(&seen, &expected, &state.exit_node.name);
    Ok(VerifyOutput {
        ok: verdict.ok,
        route: input.route,
        address_seen: Some(seen),
        exit_node: state.exit_node.name,
        expected_by: verdict.expected_by,
        reason: verdict.reason,
    })
}
