use iii_sdk::CallRequest;
use iii_sdk::IIIClient;
use qrcode::QrCode;
use qrcode::render::svg;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::node::{dns_name, funnel_allowed, status_json};
use super::{EmptyInput, FunctionSpec, register_fn, run, run_json, spec, string_at, u64_at};
use crate::config::{SharedConfig, WorkerConfig, validate_console_url};
use crate::guard::{self, NodeAction};

pub const SHARE_ID: &str = "tailscale::share";
pub const STOP_ID: &str = "tailscale::share::stop";
pub const SERVE_LIST_ID: &str = "tailscale::serve::list";
pub const SERVE_ADD_ID: &str = "tailscale::serve::add";
pub const SERVE_REMOVE_ID: &str = "tailscale::serve::remove";
pub const SERVE_RESET_ID: &str = "tailscale::serve::reset";

const SHARE_DESC: &str = "Share the local iii Console. Serve is tailnet-only and the default; Funnel is public and requires allow_funnel in the configuration plus confirm_public in the request.";
const STOP_DESC: &str = "Stop one Console share by mode, HTTPS port, and path. mode=funnel removes public access and keeps the tailnet-only route (restore_error says why when it could not); mode=serve removes the route entirely. Other routes are never reset.";
const SERVE_LIST_DESC: &str =
    "List every Serve and Funnel route on this node with its URL, target, and visibility.";
const SERVE_ADD_DESC: &str = "Publish any local service, port, or directory on this node over Tailscale Serve (tailnet only) or Funnel (public; needs allow_funnel and confirm_public).";
const SERVE_REMOVE_DESC: &str = "Remove one route by mode, HTTPS port, and path. mode=funnel removes public access and keeps the tailnet-only route with its original target; mode=serve removes the route entirely.";
const SERVE_RESET_DESC: &str = "Remove every Serve and Funnel route this worker published, and no other route on this node. Requires confirm=true.";

const FUNNEL_PORTS: [u16; 3] = [443, 8443, 10000];
const CONSOLE_STATUS_ID: &str = "ade::status";
const CONSOLE_STATUS_TIMEOUT_MS: u64 = 5_000;

pub fn catalog() -> Vec<FunctionSpec> {
    vec![
        spec::<ShareInput, ShareOutput>(SHARE_ID, SHARE_DESC),
        spec::<StopInput, StopOutput>(STOP_ID, STOP_DESC),
        spec::<EmptyInput, RoutesOutput>(SERVE_LIST_ID, SERVE_LIST_DESC),
        spec::<ServeAddInput, ShareOutput>(SERVE_ADD_ID, SERVE_ADD_DESC),
        spec::<StopInput, StopOutput>(SERVE_REMOVE_ID, SERVE_REMOVE_DESC),
        spec::<ResetInput, RoutesOutput>(SERVE_RESET_ID, SERVE_RESET_DESC),
    ]
}

pub fn register(iii: &IIIClient, config: &SharedConfig) {
    register_fn!(iii, config, SHARE_ID, SHARE_DESC, ShareInput, share, engine);
    register_fn!(iii, config, STOP_ID, STOP_DESC, StopInput, stop, engine);
    register_fn!(
        iii,
        config,
        SERVE_LIST_ID,
        SERVE_LIST_DESC,
        EmptyInput,
        serve_list
    );
    register_fn!(
        iii,
        config,
        SERVE_ADD_ID,
        SERVE_ADD_DESC,
        ServeAddInput,
        serve_add
    );
    register_fn!(
        iii,
        config,
        SERVE_REMOVE_ID,
        SERVE_REMOVE_DESC,
        StopInput,
        serve_remove
    );
    register_fn!(
        iii,
        config,
        SERVE_RESET_ID,
        SERVE_RESET_DESC,
        ResetInput,
        serve_reset
    );
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShareMode {
    Serve,
    Funnel,
}

impl ShareMode {
    fn command(self) -> &'static str {
        match self {
            Self::Serve => "serve",
            Self::Funnel => "funnel",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Route {
    /// `serve` for a tailnet-only route, `funnel` when the same listener is also published to the internet.
    pub mode: ShareMode,
    /// MagicDNS host name the route answers on.
    pub host: String,
    /// HTTPS port of the listener.
    pub port: u16,
    /// URL path prefix the route serves.
    pub path: String,
    /// Local target the route proxies to, or the file path it serves.
    pub target: String,
    /// Full HTTPS URL a device opens to reach the route.
    pub url: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RoutesOutput {
    /// Active Serve and Funnel routes on this node.
    pub routes: Vec<Route>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ShareInput {
    /// `serve` (tailnet only, default) or `funnel` (public internet).
    #[serde(default = "default_mode")]
    pub mode: ShareMode,
    /// HTTPS port for the listener; defaults to the configured port. Funnel accepts 443, 8443, and 10000.
    pub https_port: Option<u16>,
    /// URL path prefix to serve the Console under; defaults to `/`.
    #[serde(default = "default_path")]
    pub path: String,
    /// Required `true` for Funnel: acknowledges that the Console becomes reachable by anyone with the link.
    #[serde(default)]
    pub confirm_public: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ServeAddInput {
    /// `serve` (tailnet only, default) or `funnel` (public internet).
    #[serde(default = "default_mode")]
    pub mode: ShareMode,
    /// HTTPS port for the listener; defaults to the configured port. Funnel accepts 443, 8443, and 10000.
    pub https_port: Option<u16>,
    /// URL path prefix to publish under; defaults to `/`.
    #[serde(default = "default_path")]
    pub path: String,
    /// Local port (`3000`), loopback URL (`http://127.0.0.1:3000`,
    /// `https+insecure://localhost:8443`), or absolute file/directory path to
    /// publish.
    pub target: String,
    /// Required `true` for Funnel: acknowledges that the target becomes reachable by anyone with the link.
    #[serde(default)]
    pub confirm_public: bool,
}

fn default_mode() -> ShareMode {
    ShareMode::Serve
}

fn default_path() -> String {
    "/".to_string()
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShareStage {
    AuthorizationRequired,
    Ready,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ShareOutput {
    /// `ready` when the route is live; `authorization_required` when Funnel must first be enabled for this node.
    pub stage: ShareStage,
    /// Mode that was requested.
    pub mode: ShareMode,
    /// True when the route is reachable from the public internet.
    pub public: bool,
    /// URL to open: the published route, or the Tailscale authorization page when `stage` is `authorization_required`.
    pub url: String,
    /// QR code for `url` as inline SVG markup.
    pub qr_svg: String,
    /// Tailscale page that enables Funnel for this node, present only when authorization is required.
    pub authorization_url: Option<String>,
    /// Local target the route proxies to.
    pub target: String,
    /// HTTPS port of the listener.
    pub https_port: u16,
    /// URL path prefix the route serves.
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StopInput {
    /// Mode of the route to stop.
    pub mode: ShareMode,
    /// HTTPS port of the route to stop.
    pub https_port: u16,
    /// URL path prefix of the route to stop; defaults to `/`.
    #[serde(default = "default_path")]
    pub path: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StopOutput {
    /// True when the route was changed.
    pub stopped: bool,
    /// Mode that was stopped.
    pub mode: ShareMode,
    /// HTTPS port of the route.
    pub https_port: u16,
    /// URL path prefix of the route.
    pub path: String,
    /// Route that remains on that listener and path after the call, if any.
    pub remaining: Option<Route>,
    /// mode=funnel only: why the tailnet-only route was not restored after public
    /// access was removed. Call `tailscale::share` with mode=serve once it is fixed.
    pub restore_error: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ResetInput {
    /// Must be `true`: every Serve and Funnel route this worker published is removed.
    #[serde(default)]
    pub confirm: bool,
}

async fn share(
    iii: &IIIClient,
    config: &WorkerConfig,
    input: ShareInput,
) -> Result<ShareOutput, String> {
    let target = console_url(iii, config).await?;
    publish(
        config,
        input.mode,
        input.https_port,
        &input.path,
        &target,
        input.confirm_public,
    )
    .await
}

/// The Console origin to publish: the configured `console_url`, else this project's ADE.
async fn console_url(iii: &IIIClient, config: &WorkerConfig) -> Result<String, String> {
    if !config.console_url.is_empty() {
        return validate_console_url(&config.console_url);
    }
    let status = iii
        .call(CallRequest {
            function_id: CONSOLE_STATUS_ID.to_string(),
            payload: serde_json::json!({}),
            action: None,
            timeout_ms: Some(CONSOLE_STATUS_TIMEOUT_MS),
        })
        .await
        .map_err(|error| error.to_string());
    console_url_from_status(status)
}

/// Reads the ADE origin from a `ade::status` reply: its `url`, else loopback on its
/// `http_port`. Never guesses a port, so another project's ADE is never published.
pub fn console_url_from_status(status: Result<Value, String>) -> Result<String, String> {
    let status = status.map_err(|error| {
        format!("this project's ADE is not reachable (ade::status: {error}); start this project's ADE, or set console_url to this project's own ADE URL — never another project's")
    })?;
    let url = match (string_at(&status, "/url"), u64_at(&status, "/http_port")) {
        (Some(url), _) => url,
        (None, Some(port)) => format!("http://127.0.0.1:{port}"),
        (None, None) => {
            return Err("ade::status reported neither url nor http_port; set console_url to this project's own ADE URL".to_string());
        }
    };
    validate_console_url(&url).map_err(|error| format!("ade::status reported {url}: {error}"))
}

async fn serve_add(config: &WorkerConfig, input: ServeAddInput) -> Result<ShareOutput, String> {
    let target = validate_target(&input.target)?;
    publish(
        config,
        input.mode,
        input.https_port,
        &input.path,
        &target,
        input.confirm_public,
    )
    .await
}

async fn publish(
    config: &WorkerConfig,
    mode: ShareMode,
    https_port: Option<u16>,
    path: &str,
    target: &str,
    confirm_public: bool,
) -> Result<ShareOutput, String> {
    let port = https_port
        .or((config.default_https_port != 0).then_some(config.default_https_port))
        .ok_or("https_port is required: name the port to publish on")?;
    let path = normalize_path(path)?;
    validate_port(mode, port)?;
    guard::allow_port(config, port)?;
    if mode == ShareMode::Funnel {
        guard::allow(config, NodeAction::Funnel)?;
    }
    if mode == ShareMode::Funnel && (!config.allow_funnel || !confirm_public) {
        return Err("public Funnel requires allow_funnel=true in the configuration and confirm_public=true in this request".to_string());
    }

    let state = status_json(config).await?;
    if string_at(&state, "/BackendState").as_deref() != Some("Running") {
        return Err("Tailscale is not running; connect Tailscale before publishing".to_string());
    }
    if mode == ShareMode::Funnel && !funnel_allowed(&state) {
        let node_id = string_at(&state, "/Self/ID")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                "Tailscale did not report a node ID for Funnel authorization".to_string()
            })?;
        let authorization_url = format!("https://login.tailscale.com/f/funnel?node={node_id}");
        return Ok(ShareOutput {
            stage: ShareStage::AuthorizationRequired,
            mode,
            public: false,
            url: authorization_url.clone(),
            qr_svg: qr_svg(&authorization_url)?,
            authorization_url: Some(authorization_url),
            target: target.to_string(),
            https_port: port,
            path,
        });
    }

    let dns_name = dns_name(&state)
        .ok_or_else(|| "Tailscale did not report a MagicDNS name for this device".to_string())?;

    // Funnel is per port: publishing with it makes every route on the port public, and
    // publishing without it makes every route on the port tailnet-only. A port keeps one mode.
    let ours = guard::published::all()?;
    let clash: Vec<String> = normalize_routes(&serve_status(config).await?)
        .into_iter()
        .filter(|route| route.port == port && route.path != path && route.mode != mode)
        .map(|route| route.path)
        .collect();
    if !clash.is_empty() {
        let (theirs, would) = match mode {
            ShareMode::Funnel => ("tailnet-only", "public"),
            ShareMode::Serve => ("public", "tailnet-only"),
        };
        return Err(format!(
            "refused: Funnel is per port, and port {port} also serves {} {theirs}, which this would make {would}; publish on another port",
            clash.join(", ")
        ));
    }

    // Recorded before the CLI runs, so a route that goes live is never one reset cannot find.
    let previous = ours
        .iter()
        .find(|e| e.port == port && e.path == path)
        .cloned();
    guard::published::record(guard::published::Entry {
        mode,
        port,
        path: path.clone(),
        target: String::new(),
    })?;
    let port_arg = port.to_string();
    let published = run(
        config,
        &[
            mode.command(),
            "--bg",
            "--yes",
            "--https",
            &port_arg,
            "--set-path",
            &path,
            target,
        ],
    )
    .await;
    if let Err(error) = published {
        // Nothing changed unless it timed out, when it may have: then the record stays.
        if !error.contains("timed out") {
            let _ = match previous {
                Some(entry) => guard::published::record(entry),
                None => guard::published::forget(port, &path),
            };
        }
        return Err(error);
    }
    // The target as the node lists it, so reset can tell a route other software put there since.
    if let Some(listed) = serve_status(config).await.ok().and_then(|value| {
        normalize_routes(&value)
            .into_iter()
            .find(|route| route.port == port && route.path == path)
    }) {
        guard::published::record(guard::published::Entry {
            mode,
            port,
            path: path.clone(),
            target: listed.target,
        })?;
    }
    let url = route_url(&dns_name, port, &path);
    Ok(ShareOutput {
        stage: ShareStage::Ready,
        mode,
        public: mode == ShareMode::Funnel,
        qr_svg: qr_svg(&url)?,
        url,
        authorization_url: None,
        target: target.to_string(),
        https_port: port,
        path,
    })
}

async fn stop(
    iii: &IIIClient,
    config: &WorkerConfig,
    input: StopInput,
) -> Result<StopOutput, String> {
    stop_route(config, input, Some(iii)).await
}

async fn serve_remove(config: &WorkerConfig, input: StopInput) -> Result<StopOutput, String> {
    stop_route(config, input, None).await
}

/// `console` re-serves the Console when Funnel is stopped on a route Serve no longer lists.
async fn stop_route(
    config: &WorkerConfig,
    input: StopInput,
    console: Option<&IIIClient>,
) -> Result<StopOutput, String> {
    let path = normalize_path(&input.path)?;
    validate_port(input.mode, input.https_port)?;
    guard::allow_port(config, input.https_port)?;
    let port = input.https_port.to_string();
    let listed = match serve_status(config).await {
        Ok(value) => normalize_routes(&value),
        // Stopping Funnel needs the port's routes, or it could turn Funnel off for others.
        Err(error) if input.mode == ShareMode::Funnel => return Err(error),
        Err(_) => Vec::new(),
    };
    if input.mode == ShareMode::Funnel {
        // Funnel is per port: keeping this path on the tailnet turns it off for the whole port.
        let public: Vec<String> = listed
            .iter()
            .filter(|route| {
                route.port == input.https_port
                    && route.path != path
                    && route.mode == ShareMode::Funnel
            })
            .map(|route| route.path.clone())
            .collect();
        if !public.is_empty() {
            return Err(format!(
                "refused: Funnel is per port, and port {} also serves {} public, which keeping this path on the tailnet would make tailnet-only; remove the route with mode=serve instead",
                input.https_port,
                public.join(", ")
            ));
        }
    }
    let existing = listed
        .into_iter()
        .find(|route| route.port == input.https_port && route.path == path);
    let off = |command: &'static str| {
        let port = port.clone();
        let path = path.clone();
        async move {
            run(
                config,
                &[
                    command,
                    "--yes",
                    "--https",
                    &port,
                    "--set-path",
                    &path,
                    "off",
                ],
            )
            .await
        }
    };
    let mut restore_error = None;
    if input.mode == ShareMode::Funnel {
        off("funnel").await?;
        let lookup = match (&existing, console) {
            (None, Some(iii)) => Some(console_url(iii, config).await),
            _ => None,
        };
        let target;
        (target, restore_error) = restore_target(existing, lookup);
        if let Some(target) = target {
            run(
                config,
                &[
                    "serve",
                    "--bg",
                    "--yes",
                    "--https",
                    &port,
                    "--set-path",
                    &path,
                    &target,
                ],
            )
            .await?;
        }
    } else {
        off("serve").await?;
    }
    let remaining = serve_status(config)
        .await
        .map(|value| normalize_routes(&value))
        .unwrap_or_default()
        .into_iter()
        .find(|route| route.port == input.https_port && route.path == path);
    // Keep the record of this worker's own routes true; a route it did not publish stays unrecorded.
    if guard::published::all()?
        .iter()
        .any(|e| e.port == input.https_port && e.path == path)
    {
        match &remaining {
            None => guard::published::forget(input.https_port, &path)?,
            Some(route) => guard::published::record(guard::published::Entry {
                mode: route.mode,
                port: route.port,
                path: path.clone(),
                target: route.target.clone(),
            })?,
        }
    }
    Ok(StopOutput {
        stopped: true,
        mode: input.mode,
        https_port: input.https_port,
        path,
        remaining,
        restore_error,
    })
}

/// The tailnet-only route to restore after Funnel is turned off: the route Serve
/// listed, else this project's ADE. Funnel is already off at that point, so a
/// failed ADE lookup is reported beside that applied change, not as a failure.
fn restore_target(
    existing: Option<Route>,
    lookup: Option<Result<String, String>>,
) -> (Option<String>, Option<String>) {
    match (existing, lookup) {
        (Some(route), _) => (Some(route.target), None),
        (None, Some(Ok(url))) => (Some(url), None),
        (None, Some(Err(error))) => (
            None,
            Some(format!(
                "the tailnet-only route was not restored: {error}; call tailscale::share with mode=serve once this project's ADE is running"
            )),
        ),
        (None, None) => (None, None),
    }
}

async fn serve_list(config: &WorkerConfig, _: EmptyInput) -> Result<RoutesOutput, String> {
    let value = serve_status(config).await?;
    Ok(RoutesOutput {
        routes: normalize_routes(&value),
    })
}

/// Removes the routes this worker published, and no others: routes other software on this
/// node depends on stay.
async fn serve_reset(config: &WorkerConfig, input: ResetInput) -> Result<RoutesOutput, String> {
    if !input.confirm {
        return Err(
            "serve reset removes every route this worker published; pass confirm=true".to_string(),
        );
    }
    guard::allow(config, NodeAction::Reset)?;
    let ours: Vec<_> = guard::published::all()?
        .into_iter()
        .filter(|entry| guard::allow_port(config, entry.port).is_ok())
        .collect();
    // A route at a recorded place with another target is other software's now: it stays, and
    // is no longer counted as this worker's.
    let before = normalize_routes(&serve_status(config).await?);
    let mut ours = ours;
    for entry in ours.clone() {
        let replaced = before.iter().any(|route| {
            route.port == entry.port
                && route.path == entry.path
                && !entry.target.is_empty()
                && route.target != entry.target
        });
        if replaced {
            guard::published::forget(entry.port, &entry.path)?;
            ours.retain(|e| e != &entry);
        }
    }
    let mut errors = std::collections::HashMap::new();
    for entry in &ours {
        let port = entry.port.to_string();
        // `serve … off` removes a route whatever its mode, and turns Funnel off once its port
        // has no routes left; `funnel … off` would first check the node may still use Funnel,
        // and wait or do nothing when it may not. A route already gone is not an error.
        let off = [
            "serve",
            "--yes",
            "--https",
            &port,
            "--set-path",
            &entry.path,
            "off",
        ];
        match run(config, &off).await {
            Ok(()) => {}
            Err(error) if error.contains("does not exist") || error.contains("not found") => {}
            Err(error) => {
                errors.insert((entry.port, entry.path.clone()), error);
            }
        }
    }
    // What the node lists decides: a route still there stays recorded and is reported.
    let routes = normalize_routes(&serve_status(config).await?);
    let mut left = Vec::new();
    for entry in &ours {
        // Funnel is per port: it stays on while the port has routes, those of other software too.
        let public_port = format!(
            "port {} is still public through Funnel for routes this worker did not publish",
            entry.port
        );
        if entry.mode == ShareMode::Funnel
            && !left.contains(&public_port)
            && routes.iter().any(|route| {
                route.port == entry.port
                    && route.mode == ShareMode::Funnel
                    && !ours
                        .iter()
                        .any(|e| e.port == route.port && e.path == route.path)
            })
        {
            left.push(public_port);
        }
        if routes
            .iter()
            .any(|route| route.port == entry.port && route.path == entry.path)
        {
            let why = errors
                .remove(&(entry.port, entry.path.clone()))
                .unwrap_or_else(|| "still listed after `off`".to_string());
            left.push(format!("{}{} ({why})", entry.port, entry.path));
        } else {
            guard::published::forget(entry.port, &entry.path)?;
        }
    }
    if !left.is_empty() {
        return Err(format!(
            "serve reset removed what it could; these routes this worker published are still there: {}",
            left.join("; ")
        ));
    }
    Ok(RoutesOutput { routes })
}

fn qr_svg(value: &str) -> Result<String, String> {
    QrCode::new(value.as_bytes())
        .map_err(|error| format!("could not generate QR code: {error}"))
        .map(|code| {
            code.render::<svg::Color>()
                .min_dimensions(240, 240)
                .dark_color(svg::Color("#11170f"))
                .light_color(svg::Color("#ffffff"))
                .build()
        })
}

pub fn validate_port(mode: ShareMode, port: u16) -> Result<(), String> {
    if port == 0 {
        return Err("https_port must be between 1 and 65535".to_string());
    }
    if mode == ShareMode::Funnel && !FUNNEL_PORTS.contains(&port) {
        return Err("Tailscale Funnel supports HTTPS ports 443, 8443, and 10000".to_string());
    }
    Ok(())
}

pub fn normalize_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Ok("/".to_string());
    }
    if !trimmed.starts_with('/') {
        return Err("path must start with /".to_string());
    }
    if trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains("..")
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(
            "path must not contain whitespace, query, fragment, or .. segments".to_string(),
        );
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

pub fn validate_target(raw: &str) -> Result<String, String> {
    let target = raw.trim();
    if target.is_empty() || target.starts_with('-') || target.chars().any(char::is_whitespace) {
        return Err("target must be a port, a loopback URL, or an absolute path".to_string());
    }
    if target.chars().all(|c| c.is_ascii_digit()) {
        let port: u32 = target
            .parse()
            .map_err(|_| "target port is not a number".to_string())?;
        if port == 0 || port > 65_535 {
            return Err("target port must be between 1 and 65535".to_string());
        }
        return Ok(target.to_string());
    }
    if target.starts_with('/') {
        return Ok(target.to_string());
    }
    let lower = target.to_ascii_lowercase();
    let schemes = [
        "http://",
        "https://",
        "http+insecure://",
        "https+insecure://",
    ];
    let Some(scheme) = schemes.iter().find(|scheme| lower.starts_with(*scheme)) else {
        return Err("target must be a port, a loopback URL, or an absolute path".to_string());
    };
    let rest = &lower[scheme.len()..];
    let host = match rest.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => rest.split(['/', ':']).next().unwrap_or_default(),
    };
    if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
        return Err("target URL must point at 127.0.0.1, localhost, or ::1".to_string());
    }
    Ok(target.to_string())
}

pub fn route_url(host: &str, port: u16, path: &str) -> String {
    let suffix = if path == "/" { "" } else { path };
    if port == 443 {
        format!("https://{host}{suffix}/")
    } else {
        format!("https://{host}:{port}{suffix}/")
    }
}

pub(crate) async fn serve_status(config: &WorkerConfig) -> Result<Value, String> {
    run_json(config, &["serve", "status", "--json"]).await
}

fn split_host_port(listener: &str) -> Option<(String, u16)> {
    let (host, port) = listener.rsplit_once(':')?;
    let host = host.trim_matches(|c| c == '[' || c == ']');
    Some((host.to_string(), port.parse().ok()?))
}

fn handler_target(handler: &Value) -> Option<String> {
    ["Proxy", "Path", "Text"]
        .iter()
        .find_map(|key| handler.get(*key).and_then(Value::as_str))
        .map(ToOwned::to_owned)
}

pub fn normalize_routes(config: &Value) -> Vec<Route> {
    let mut routes = Vec::new();
    let Some(web) = config.get("Web").and_then(Value::as_object) else {
        return routes;
    };
    for (listener, entry) in web {
        let Some((host, port)) = split_host_port(listener) else {
            continue;
        };
        let public = config
            .pointer(&format!(
                "/AllowFunnel/{}",
                listener.replace('~', "~0").replace('/', "~1")
            ))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mode = if public {
            ShareMode::Funnel
        } else {
            ShareMode::Serve
        };
        let Some(handlers) = entry.get("Handlers").and_then(Value::as_object) else {
            continue;
        };
        for (path, handler) in handlers {
            let Some(target) = handler_target(handler) else {
                continue;
            };
            let path = if path.is_empty() { "/" } else { path.as_str() };
            routes.push(Route {
                mode,
                host: host.clone(),
                port,
                path: path.to_string(),
                target,
                url: route_url(&host, port, path),
            });
        }
    }
    routes.sort_by(|left, right| {
        (&left.host, left.port, &left.path).cmp(&(&right.host, right.port, &right.path))
    });
    routes
}

#[cfg(test)]
mod tests {
    use crate::guard::{NodeAction, NodeGuard};

    fn guarded() -> WorkerConfig {
        WorkerConfig {
            // Never reached: every case below is refused before the CLI runs.
            tailscale_binary: "/nonexistent/tailscale".into(),
            node_guard: Some(NodeGuard {
                ports: vec![10000],
                allow: NodeAction::all_but(&[NodeAction::Reset, NodeAction::Funnel]),
            }),
            ..WorkerConfig::default()
        }
    }

    #[tokio::test]
    async fn protected_ports_and_refused_actions_never_reach_the_cli() {
        let config = guarded();
        let to_443 = publish(
            &config,
            ShareMode::Serve,
            Some(443),
            "/",
            "http://127.0.0.1:1",
            false,
        )
        .await;
        assert!(to_443.unwrap_err().starts_with("refused:"));
        let funnel = publish(
            &config,
            ShareMode::Funnel,
            Some(10000),
            "/",
            "http://127.0.0.1:1",
            true,
        )
        .await;
        assert!(funnel.unwrap_err().contains("`funnel`"));
        let stop = stop_route(
            &config,
            StopInput {
                mode: ShareMode::Serve,
                https_port: 8443,
                path: "/".into(),
            },
            None,
        )
        .await;
        assert!(stop.unwrap_err().starts_with("refused:"));
        let reset = serve_reset(&config, ResetInput { confirm: true }).await;
        assert!(reset.unwrap_err().contains("`reset`"));
    }

    #[tokio::test]
    async fn a_publish_without_a_port_is_refused_by_default() {
        let config = WorkerConfig {
            tailscale_binary: "/nonexistent/tailscale".into(),
            ..WorkerConfig::default()
        };
        let error = publish(
            &config,
            ShareMode::Serve,
            None,
            "/",
            "http://127.0.0.1:1",
            false,
        )
        .await
        .unwrap_err();
        assert!(error.contains("https_port is required"), "{error}");
    }

    /// A stand-in CLI that records its arguments and answers `serve status` with nothing.
    fn fake_cli(dir: &std::path::Path) -> String {
        let path = dir.join("tailscale");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"$@\" >> {}/calls.log\ncase \"$*\" in *\"--https 11000\"*) echo 'error: handler does not exist' >&2; exit 1 ;; *\"--https 12000\"*) echo 'error: timed out' >&2; exit 1 ;; esac\ncase \"$1 $2\" in \"serve status\") echo '{{\"Web\":{{\"node.ts.net:12000\":{{\"Handlers\":{{\"/\":{{\"Proxy\":\"http://127.0.0.1:1\"}}}}}}}}}}' ;; esac\n",
                dir.display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path.display().to_string()
    }

    /// The record of published routes lives where an environment variable says, which is the
    /// whole process's: one test at a time uses it.
    static LEDGER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn reset_removes_only_the_routes_this_worker_published() {
        let _ledger = LEDGER.lock().await;
        let dir = std::env::temp_dir().join(format!("ts-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: only this test reads the state directory, and it sets it before anything else.
        unsafe { std::env::set_var("III_TAILSCALE_STATE_DIR", &dir) };
        crate::guard::published::record(crate::guard::published::Entry {
            mode: ShareMode::Funnel,
            port: 10000,
            path: "/".into(),
            target: String::new(),
        })
        .unwrap();
        crate::guard::published::record(crate::guard::published::Entry {
            mode: ShareMode::Serve,
            port: 11000,
            path: "/".into(),
            target: String::new(),
        })
        .unwrap();
        crate::guard::published::record(crate::guard::published::Entry {
            mode: ShareMode::Serve,
            port: 443,
            path: "/".into(),
            target: String::new(),
        })
        .unwrap();
        // Its `off` fails and the node still lists it.
        crate::guard::published::record(crate::guard::published::Entry {
            mode: ShareMode::Serve,
            port: 12000,
            path: "/".into(),
            target: String::new(),
        })
        .unwrap();
        let config = WorkerConfig {
            tailscale_binary: fake_cli(&dir),
            node_guard: Some(NodeGuard {
                ports: vec![10000, 11000, 12000],
                allow: NodeAction::ALL.to_vec(),
            }),
            ..WorkerConfig::default()
        };
        let error = serve_reset(&config, ResetInput { confirm: true })
            .await
            .unwrap_err();
        assert!(
            error.contains("12000/ (error: timed out)") && !error.contains("10000"),
            "{error}"
        );
        let calls = std::fs::read_to_string(dir.join("calls.log")).unwrap();
        assert!(
            !calls.contains("reset"),
            "never `serve reset` or `funnel reset`: {calls}"
        );
        assert!(
            calls.contains("serve --yes --https 10000 --set-path / off"),
            "a Funnel route is removed with `serve … off`: {calls}"
        );
        assert!(
            !calls.contains("funnel --yes"),
            "never `funnel … off`, which checks the node may use Funnel: {calls}"
        );
        assert!(
            calls.contains("serve --yes --https 11000")
                && calls.contains("serve --yes --https 12000"),
            "a failing route does not stop the rest: {calls}"
        );
        assert!(
            !calls.contains("443 --set-path"),
            "a protected port is left alone: {calls}"
        );
        let mut left: Vec<u16> = crate::guard::published::all()
            .unwrap()
            .iter()
            .map(|e| e.port)
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec![443, 12000],
            "the protected route and the one still listed stay recorded"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn a_skipped_tailnet_restore_is_reported_not_hidden() {
        let route = Route {
            mode: ShareMode::Funnel,
            host: "node.ts.net".to_string(),
            port: 443,
            path: "/".to_string(),
            target: "http://127.0.0.1:3213/".to_string(),
            url: "https://node.ts.net/".to_string(),
        };
        // The listed route wins; the ADE is not asked.
        assert_eq!(
            restore_target(Some(route), None),
            (Some("http://127.0.0.1:3213/".to_string()), None)
        );
        assert_eq!(
            restore_target(None, Some(Ok("http://127.0.0.1:3214/".to_string()))),
            (Some("http://127.0.0.1:3214/".to_string()), None)
        );
        let (target, error) = restore_target(None, Some(Err("ADE down".to_string())));
        assert_eq!(target, None);
        let error = error.expect("a skipped restore must be reported");
        assert!(error.contains("not restored") && error.contains("ADE down"));
        assert!(error.contains("mode=serve"));
        assert_eq!(restore_target(None, None), (None, None));
    }

    #[test]
    fn funnel_requires_supported_port() {
        assert!(validate_port(ShareMode::Funnel, 443).is_ok());
        assert!(validate_port(ShareMode::Funnel, 8443).is_ok());
        assert!(validate_port(ShareMode::Funnel, 10000).is_ok());
        assert!(validate_port(ShareMode::Funnel, 3113).is_err());
        assert!(validate_port(ShareMode::Serve, 3113).is_ok());
        assert!(validate_port(ShareMode::Serve, 0).is_err());
    }

    #[test]
    fn paths_are_strict_and_normalized() {
        assert_eq!(normalize_path("/remote/").unwrap(), "/remote");
        assert_eq!(normalize_path("").unwrap(), "/");
        assert!(normalize_path("remote").is_err());
        assert!(normalize_path("/../admin").is_err());
        assert!(normalize_path("/a b").is_err());
    }

    #[test]
    fn targets_are_ports_loopback_urls_or_paths() {
        assert_eq!(validate_target("3000").unwrap(), "3000");
        assert_eq!(
            validate_target("http://127.0.0.1:3000").unwrap(),
            "http://127.0.0.1:3000"
        );
        assert_eq!(
            validate_target("https+insecure://localhost:8443").unwrap(),
            "https+insecure://localhost:8443"
        );
        assert_eq!(validate_target("/srv/site").unwrap(), "/srv/site");
        assert_eq!(
            validate_target("http://[::1]:3000").unwrap(),
            "http://[::1]:3000"
        );
        assert!(validate_target("http://example.com").is_err());
        assert!(validate_target("http://[2001:db8::1]:3000").is_err());
        assert!(validate_target("70000").is_err());
        assert!(validate_target("--bg").is_err());
        assert!(validate_target("relative/path").is_err());
    }

    #[test]
    fn route_urls_omit_the_default_port_and_root_path() {
        assert_eq!(route_url("node.ts.net", 443, "/"), "https://node.ts.net/");
        assert_eq!(
            route_url("node.ts.net", 8443, "/remote"),
            "https://node.ts.net:8443/remote/"
        );
    }

    #[test]
    fn routes_come_from_web_handlers_and_allow_funnel() {
        let value = serde_json::json!({
            "TCP": {"443": {"HTTPS": true}, "8443": {"HTTPS": true}},
            "Web": {
                "node.ts.net:443": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3113"}}},
                "node.ts.net:8443": {"Handlers": {"/remote": {"Proxy": "http://127.0.0.1:3113"}, "/files": {"Path": "/srv"}}}
            },
            "AllowFunnel": {"node.ts.net:8443": true},
            "Secret": "nodekey:private"
        });
        let routes = normalize_routes(&value);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].mode, ShareMode::Serve);
        assert_eq!(routes[0].url, "https://node.ts.net/");
        assert_eq!(routes[1].mode, ShareMode::Funnel);
        assert_eq!(routes[1].path, "/files");
        assert_eq!(routes[1].target, "/srv");
        assert_eq!(routes[2].url, "https://node.ts.net:8443/remote/");
    }

    #[test]
    fn console_url_comes_from_this_projects_ade() {
        let status = serde_json::json!({"url": "http://[::1]:3114", "http_port": 3114});
        assert_eq!(
            console_url_from_status(Ok(status)).unwrap(),
            "http://[::1]:3114/"
        );
        let released = serde_json::json!({"http_port": 3114, "engine_url": "ws://127.0.0.1:49134"});
        assert_eq!(
            console_url_from_status(Ok(released)).unwrap(),
            "http://127.0.0.1:3114/"
        );
        let shorthand = serde_json::json!({"url": "http://0x7f.1:3114"});
        assert_eq!(
            console_url_from_status(Ok(shorthand)).unwrap(),
            "http://127.0.0.1:3114/"
        );
        let missing = console_url_from_status(Err("function_not_found".to_string())).unwrap_err();
        assert!(missing.contains("set console_url"), "{missing}");
        assert!(!missing.contains("3113"), "{missing}");
        let remote = serde_json::json!({"url": "http://192.168.1.5:3113", "http_port": 3113});
        assert!(console_url_from_status(Ok(remote)).is_err());
    }

    #[test]
    fn empty_serve_config_yields_no_routes() {
        assert!(normalize_routes(&serde_json::json!({})).is_empty());
        assert!(normalize_routes(&serde_json::json!({"Web": {"bad": {}}})).is_empty());
    }

    /// A CLI for a running node allowed to use Funnel, where other software serves `/app` on
    /// port 8443 to the tailnet and `/site` on port 10000 publicly.
    fn shared_port_cli(dir: &std::path::Path) -> String {
        let path = dir.join("tailscale");
        let status = r#"{"BackendState":"Running","Self":{"ID":"n1","DNSName":"node.ts.net.","Capabilities":["https://tailscale.com/cap/funnel"]}}"#;
        let serve = r#"{"Web":{"node.ts.net:8443":{"Handlers":{"/app":{"Proxy":"http://127.0.0.1:9"}}},"node.ts.net:10000":{"Handlers":{"/site":{"Proxy":"http://127.0.0.1:8"}}}},"AllowFunnel":{"node.ts.net:10000":true}}"#;
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"$@\" >> {dir}/calls.log\ncase \"$1 $2\" in \"status --json\") echo '{status}' ;; \"serve status\") echo '{serve}' ;; esac\n",
                dir = dir.display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path.display().to_string()
    }

    #[tokio::test]
    async fn funnel_is_refused_on_a_port_that_serves_others_and_reset_says_what_stays_public() {
        let _ledger = LEDGER.lock().await;
        let dir = std::env::temp_dir().join(format!("ts-funnel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: tests that read the record hold LEDGER while they set and use it.
        unsafe { std::env::set_var("III_TAILSCALE_STATE_DIR", &dir) };
        let config = WorkerConfig {
            tailscale_binary: shared_port_cli(&dir),
            allow_funnel: true,
            ..WorkerConfig::default()
        };
        let error = publish(
            &config,
            ShareMode::Funnel,
            Some(8443),
            "/x",
            "http://127.0.0.1:1",
            true,
        )
        .await
        .unwrap_err();
        assert!(
            error.starts_with("refused:") && error.contains("/app tailnet-only"),
            "Funnel would make /app public: {error}"
        );
        let error = publish(
            &config,
            ShareMode::Serve,
            Some(10000),
            "/x",
            "http://127.0.0.1:1",
            false,
        )
        .await
        .unwrap_err();
        assert!(
            error.starts_with("refused:") && error.contains("/site public"),
            "a tailnet-only route would turn Funnel off for /site: {error}"
        );
        let calls = std::fs::read_to_string(dir.join("calls.log")).unwrap();
        assert!(!calls.contains("--bg"), "nothing was published: {calls}");
        // Nor is a path kept on the tailnet while the port stays public for /site.
        let error = stop_route(
            &config,
            StopInput {
                mode: ShareMode::Funnel,
                https_port: 10000,
                path: "/x".into(),
            },
            None,
        )
        .await
        .unwrap_err();
        assert!(
            error.starts_with("refused:") && error.contains("/site public"),
            "{error}"
        );
        let calls = std::fs::read_to_string(dir.join("calls.log")).unwrap();
        assert!(!calls.contains(" off"), "nothing was turned off: {calls}");
        assert!(
            crate::guard::published::all().unwrap().is_empty(),
            "nothing recorded"
        );

        // Published before the other route came: reset removes it, and says the port stays public.
        crate::guard::published::record(crate::guard::published::Entry {
            mode: ShareMode::Funnel,
            port: 10000,
            path: "/x".into(),
            target: String::new(),
        })
        .unwrap();
        // Once this worker's, now other software's: the node lists another target there.
        crate::guard::published::record(crate::guard::published::Entry {
            mode: ShareMode::Serve,
            port: 8443,
            path: "/app".into(),
            target: "http://127.0.0.1:7".into(),
        })
        .unwrap();
        let error = serve_reset(&config, ResetInput { confirm: true })
            .await
            .unwrap_err();
        assert!(
            error.contains("port 10000 is still public through Funnel"),
            "{error}"
        );
        let calls = std::fs::read_to_string(dir.join("calls.log")).unwrap();
        assert!(
            !calls.contains("--https 8443 --set-path /app off"),
            "a route other software put there stays: {calls}"
        );
        assert!(crate::guard::published::all().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
