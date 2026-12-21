//! Config for the browser worker. Numeric caps are HARD ceilings — a caller
//! may ask for less per call, never more. Buffer sizes, timeouts, and the
//! scheme allowlist are read per call, so they hot-reload. `engine`,
//! `executable`, `headless`, and the viewport are read when the shared
//! browser process launches (the first live tab after boot or after every
//! tab went to sleep); `data_dir` is a startup setting.

use std::collections::BTreeMap;
use std::sync::Arc;

use arc_swap::ArcSwap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub type SharedConfig = Arc<ArcSwap<WorkerConfig>>;

/// Which browser engine the worker drives for interactive sessions. All
/// speak the Chrome DevTools Protocol, so every `browser::*` function works
/// the same; what differs is what has to be installed and how it launches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BrowserEngine {
    /// A system Chrome/Chromium/Edge, launched with a persistent profile.
    #[default]
    Chromium,
    /// [Lightpanda](https://lightpanda.io): a single binary written in Zig
    /// (DOM + V8, no rendering), no browser install, a fraction of Chrome's
    /// memory. Always headless; `lightpanda serve` is spawned on a loopback
    /// port and driven over CDP. No live view or real screenshots: it has no
    /// layout or paint, so screencast, pick mode, and computed styles are
    /// unavailable, and `file://` pages cannot be opened.
    Lightpanda,
    /// [Obscura](https://github.com/h4ckf0r0day/obscura): a single Rust
    /// binary (V8 plus its own layout and paint engine), no browser install.
    /// Always headless; `obscura serve` is spawned on a loopback port and
    /// driven over CDP. It paints, so screenshots and the live view work,
    /// but long-tail CSS and web APIs can differ from Chromium, phone
    /// emulation only resizes the viewport, and `file://` pages cannot be
    /// opened.
    Obscura,
}

impl BrowserEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            BrowserEngine::Chromium => "chromium",
            BrowserEngine::Lightpanda => "lightpanda",
            BrowserEngine::Obscura => "obscura",
        }
    }

    /// An engine the worker spawns as its own `serve` child and only
    /// connects to, rather than one chromiumoxide launches.
    pub fn is_spawned_server(self) -> bool {
        self != BrowserEngine::Chromium
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SecurityMode {
    #[default]
    Safe,
    Compat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ScraplingDefaults {
    pub impersonate: String,
    pub headless: bool,
    pub network_idle: bool,
    pub proxy: String,
    pub include_html: bool,
}

impl Default for ScraplingDefaults {
    fn default() -> Self {
        Self {
            impersonate: "chrome".to_string(),
            headless: true,
            network_idle: false,
            proxy: String::new(),
            include_html: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ScraplingConfig {
    pub security_mode: SecurityMode,
    pub chromium_executable: String,
    pub allow_loopback: bool,
    pub defaults: ScraplingDefaults,
    pub max_bulk_concurrency: u64,
    pub max_sessions: u64,
    pub session_idle_timeout_s: u64,
    pub adaptive_storage_path: String,
    pub adaptive_max_bytes: u64,
    /// Append the browser::* scraping guidance to agent system prompts.
    /// Hot-applies: flipping it in the console observes or disposes the
    /// pre-generate hook live, no restart (same knob the Python scrapling
    /// worker and the fp/web workers carry).
    pub inject_guidance: bool,
}

impl Default for ScraplingConfig {
    fn default() -> Self {
        Self {
            security_mode: SecurityMode::Safe,
            chromium_executable: String::new(),
            allow_loopback: false,
            defaults: ScraplingDefaults::default(),
            max_bulk_concurrency: 5,
            max_sessions: 8,
            session_idle_timeout_s: 900,
            adaptive_storage_path: "./data/scrapling/elements.db".to_string(),
            adaptive_max_bytes: 268_435_456,
            inject_guidance: true,
        }
    }
}

impl ScraplingConfig {
    pub fn startup_snapshot(&self) -> ScraplingStartupConfig {
        ScraplingStartupConfig {
            max_sessions: self.max_sessions,
            session_idle_timeout_s: self.session_idle_timeout_s,
            adaptive_storage_path: iii_worker_paths::resolve_path(&self.adaptive_storage_path)
                .to_string_lossy()
                .into_owned(),
        }
    }

    pub fn adaptive_quota(&self) -> Option<u64> {
        (self.security_mode == SecurityMode::Safe).then_some(self.adaptive_max_bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScraplingStartupConfig {
    pub max_sessions: u64,
    pub session_idle_timeout_s: u64,
    pub adaptive_storage_path: String,
}

pub const fn scrapling_compat_supported() -> bool {
    cfg!(all(
        feature = "scrapling-compat",
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OriginPolicyDecision {
    Allow,
    Deny,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct OriginPolicy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<OriginPolicyDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloads: Option<OriginPolicyDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploads: Option<OriginPolicyDecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scripting: Option<OriginPolicyDecision>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedOriginPolicy {
    pub access: bool,
    pub downloads: bool,
    pub uploads: bool,
    pub scripting: bool,
}

impl Default for ResolvedOriginPolicy {
    fn default() -> Self {
        Self {
            access: true,
            downloads: true,
            uploads: true,
            scripting: true,
        }
    }
}

impl OriginPolicy {
    fn resolve(&self) -> ResolvedOriginPolicy {
        let allowed = |decision| decision != Some(OriginPolicyDecision::Deny);
        ResolvedOriginPolicy {
            access: allowed(self.access),
            downloads: allowed(self.downloads),
            uploads: allowed(self.uploads),
            scripting: allowed(self.scripting),
        }
    }
}

fn configured_origin_policy_for<'a>(
    config: &'a WorkerConfig,
    raw_url: &str,
) -> Option<&'a OriginPolicy> {
    let policies = config.origin_policies.as_ref()?;
    let parsed = url::Url::parse(raw_url).ok()?;
    let origin = parsed.origin().ascii_serialization();
    let host = parsed.host_str();
    let mut host_match = None;

    for (key, policy) in policies {
        if let Ok(key_url) = url::Url::parse(key)
            && key_url.host_str().is_some()
        {
            if origin != "null" && key_url.origin().ascii_serialization() == origin {
                return Some(policy);
            }
            continue;
        }
        if host.is_some_and(|request_host| key.eq_ignore_ascii_case(request_host)) {
            host_match = Some(policy);
        }
    }

    host_match
}

pub fn origin_policy_for(config: &WorkerConfig, raw_url: &str) -> ResolvedOriginPolicy {
    configured_origin_policy_for(config, raw_url)
        .or(config.default_origin_policy.as_ref())
        .map(OriginPolicy::resolve)
        .unwrap_or_default()
}

pub fn origin_policy_config_key_for(config: &WorkerConfig, raw_url: &str) -> &'static str {
    if configured_origin_policy_for(config, raw_url).is_some() {
        "origin_policies"
    } else {
        "default_origin_policy"
    }
}

pub fn origin_label(raw_url: &str) -> String {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return raw_url.to_string();
    };
    let origin = parsed.origin().ascii_serialization();
    if origin == "null" {
        raw_url.to_string()
    } else {
        origin
    }
}

/// `frame_density` out of the box: twice the CSS pixels, what a phone's view
/// needs for legible text (measured against 1: the same tap-to-frame time
/// and frame rate, about 2.5x the bytes while the page changes, 10-15% more
/// Chromium memory).
pub const DEFAULT_FRAME_DENSITY: f64 = 2.0;

/// One operator-listed exception to the browser's host-network block. The
/// origin includes an effective port and the path prefix is slash-terminated
/// so its boundary is unambiguous.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostExceptionRule {
    origin: String,
    path_prefix: String,
    host_port: String,
}

impl HostExceptionRule {
    /// Parse an exact HTTP(S) origin and a narrow, slash-terminated path
    /// prefix. Error text deliberately does not repeat the configured value.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let shape = || {
            "expected an exact http(s) origin plus a non-root slash-terminated path prefix"
                .to_string()
        };
        // Controls are refused before trimming, which would drop a trailing one.
        if raw.chars().any(|c| c.is_ascii_control()) {
            return Err(shape());
        }
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(shape());
        }
        let url = url::Url::parse(raw).map_err(|_| shape())?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || raw_authority_has_userinfo(raw)
            || raw_path_has_dot_segment(raw)
            || url.query().is_some()
            || url.fragment().is_some()
            || raw.contains('*')
            || raw.contains(['\\', '\n', '\r', '\t'])
        {
            return Err(shape());
        }
        let path_prefix = url.path();
        if path_prefix == "/"
            || !path_prefix.starts_with('/')
            || !path_prefix.ends_with('/')
            // Encoded separators and dot segments are server-dependent and
            // can turn a prefix-looking path into another route after decode.
            || path_prefix.contains('%')
        {
            return Err(shape());
        }
        let host = url.host().ok_or_else(shape)?;
        if url.host_str().is_some_and(|host| host.ends_with('.')) {
            return Err(shape());
        }
        let host = match host {
            url::Host::Domain(host) => host.to_string(),
            url::Host::Ipv4(host) => host.to_string(),
            url::Host::Ipv6(host) => format!("[{host}]"),
        };
        let port = url.port_or_known_default().ok_or_else(shape)?;
        Ok(Self {
            origin: serialize_url_origin(&url),
            path_prefix: path_prefix.to_string(),
            host_port: format!("{host}:{port}"),
        })
    }

    pub fn allows(&self, raw_url: &str) -> bool {
        let Ok(url) = url::Url::parse(raw_url) else {
            return false;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.username() != ""
            || url.password().is_some()
            || raw_authority_has_userinfo(raw_url)
            // The parser turns a backslash into `/` and strips tabs and
            // newlines, so look at the raw text.
            || raw_url.contains('\\')
            || raw_url.chars().any(|c| c.is_ascii_control())
            || url.host_str().is_some_and(|host| host.ends_with('.'))
            || raw_path_has_dot_segment(raw_url)
            || url.path().contains('%')
            || url.path().contains('\\')
        {
            return false;
        }
        serialize_url_origin(&url) == self.origin && url.path().starts_with(&self.path_prefix)
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn path_prefix(&self) -> &str {
        &self.path_prefix
    }

    pub fn host_port(&self) -> &str {
        &self.host_port
    }

    pub fn as_config_value(&self) -> String {
        format!("{}{}", self.origin, self.path_prefix)
    }
}

/// Whether the URL's authority carries a userinfo delimiter at all, or the
/// URL is not written as `scheme://authority`. The URL parser drops an empty
/// userinfo (`https://@hub.example/`) and repairs a missing `//`
/// (`https:@hub.example/`), so this reads the raw text: anything but the
/// canonical form, and any `@` before the path, query or fragment, counts.
/// A backslash ends the authority for http(s) in the parser, so it does here.
pub(crate) fn raw_authority_has_userinfo(raw_url: &str) -> bool {
    let Some((_, rest)) = raw_url.split_once("://") else {
        return true;
    };
    let authority_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    rest[..authority_end].contains('@')
}

fn raw_path_has_dot_segment(raw_url: &str) -> bool {
    let Some((_, authority_and_path)) = raw_url.split_once("://") else {
        return false;
    };
    let Some(path_start) = authority_and_path.find(['/', '?', '#']) else {
        return false;
    };
    if authority_and_path.as_bytes()[path_start] != b'/' {
        return false;
    }
    let raw_path = authority_and_path[path_start..]
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    raw_path.split('/').any(|segment| {
        let decoded_dots = segment.to_ascii_lowercase().replace("%2e", ".");
        decoded_dots == "." || decoded_dots == ".."
    })
}

fn serialize_url_origin(url: &url::Url) -> String {
    let Some(host) = url.host() else {
        return String::new();
    };
    let host = match host {
        url::Host::Domain(host) => host.to_string(),
        url::Host::Ipv4(host) => host.to_string(),
        url::Host::Ipv6(host) => format!("[{host}]"),
    };
    let Some(port) = url.port_or_known_default() else {
        return String::new();
    };
    format!("{}://{host}:{port}", url.scheme())
}

/// Return only an HTTP(S) or WebSocket(S) URL's scheme, host, and effective
/// port. An opaque or malformed URL becomes an empty string rather than
/// echoing its input.
pub fn origin_only_url(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https" | "ws" | "wss"))
        .map(|url| serialize_url_origin(&url))
        .filter(|origin| !origin.is_empty())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct WorkerConfig {
    /// Browser engine for interactive sessions: `chromium` (default, a
    /// system Chrome/Chromium/Edge), `lightpanda` (the standalone
    /// Lightpanda binary, always headless, no rendering), or `obscura` (the
    /// standalone Obscura binary, always headless, renders). Applies the
    /// next time the browser process launches.
    pub engine: BrowserEngine,
    /// Absolute path to the engine's executable — a Chromium/Chrome binary,
    /// or the `lightpanda` / `obscura` binary for those engines. Empty
    /// string auto-detects: a system install (Chrome, Chromium, Edge), or
    /// `lightpanda` / `obscura` on PATH.
    pub executable: String,
    /// Chrome for Testing version to install instead of the current Stable
    /// build. The platform ZIP must also be pinned with `chromium_sha256`.
    #[schemars(regex(pattern = r"^[0-9]+(\.[0-9]+)+$"))]
    pub chromium_version: Option<String>,
    /// Lowercase SHA-256 digest of the Chrome for Testing ZIP for this host's
    /// platform. Required by `browser::chromium::install` when a version pin
    /// is set.
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub chromium_sha256: Option<String>,
    /// Where the browser keeps its state, like a browser's profile folder:
    /// `profile/` (cookies, localStorage, logins — shared by every regular
    /// tab), `downloads/`, and `tabs.json` (open tabs and their history, so
    /// they come back after a restart). Incognito tabs never write here.
    /// Relative to the compose project; read at startup.
    pub data_dir: String,
    /// Launch sessions headless. Set false to watch a real window locally.
    pub headless: bool,
    /// Permit launching Chromium without its sandbox on the next launch.
    /// This weakens isolation. Never enabled by a session or fetch request.
    pub allow_unsandboxed_chromium: bool,
    /// Maximum tabs kept live (with a page open) at once. Opening or waking
    /// a tab past this puts the least recently used unwatched tab to sleep;
    /// it fails only when every live tab is being watched.
    pub max_sessions: u64,
    /// Per-session console ring-buffer capacity (entries).
    pub console_buffer: u64,
    /// Per-session network ring-buffer capacity (entries).
    pub network_buffer: u64,
    /// Viewport width for new sessions (pixels).
    pub viewport_width: u32,
    /// Viewport height for new sessions (pixels).
    pub viewport_height: u32,
    /// Timeout used when the caller omits `timeout_ms` (navigation and
    /// evaluate, which take a caller `timeout_ms`).
    pub default_timeout_ms: u64,
    /// Hard ceiling on per-call timeout; caller `timeout_ms` is clamped DOWN
    /// to this.
    pub max_timeout_ms: u64,
    /// Put a tab to sleep (close its page, keep the tab) after it has gone
    /// unused and unwatched this long (ms); selecting it loads the page
    /// again. Incognito and attached tabs close instead. 0 disables.
    pub inactive_after_ms: u64,
    /// JPEG quality for `browser::screenshot` (1-100).
    pub screenshot_quality: u64,
    /// Pixel density of the live view, 1-3. The default, 2, keeps text
    /// sharp in a phone's view. Every tab renders at this density, so expect
    /// about 10-15% more Chromium memory; on a small host running many agent
    /// tabs, set 1. Screenshots, PDFs, picks and `act` coordinates stay in
    /// CSS pixels. Applies when the browser next launches.
    // Above 1 Chromium launches with `--force-device-scale-factor`, and a
    // viewer asking for a sharper picture (`browser::screencast::start` with
    // `viewer_id` and `scale`) gets frames up to this many pixels per CSS
    // pixel (the console, no scale, still gets CSS-sized frames).
    #[schemars(range(min = 1, max = 3))]
    pub frame_density: f64,
    /// JPEG quality of the live view's frames (1-100). Separate from
    /// `screenshot_quality`: agents' screenshots stay small, the view people
    /// watch stays sharp.
    pub live_view_quality: u64,
    /// URL schemes `browser::navigate` accepts. Defaults to `http` and
    /// `https`; `file` must be listed explicitly because it grants access to
    /// every path this process can read.
    ///
    pub allowed_schemes: Vec<String>,
    /// Maximum nodes serialized by `browser::snapshot` before truncation.
    pub max_snapshot_nodes: u64,
    /// Fallback access policy when no exact-origin or bare-host entry matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_origin_policy: Option<OriginPolicy>,
    /// Exact-origin and bare-host policies. Exact origins take precedence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_policies: Option<BTreeMap<String, OriginPolicy>>,
    /// Expose the session's visited-page list.
    pub allow_history_access: bool,
    /// Let callers import cookies with `browser::cookies::set`.
    pub allow_cookie_import: bool,
    /// Allow `browser::sessions::attach` to connect to an already-running
    /// browser and adopt its tabs. Off by default: attaching reaches the
    /// user's real profile with its logged-in sessions, so it is opt-in. The
    /// function refuses while `block_host_networks` or `route_resolver` is
    /// enabled because the external process cannot be forced through them.
    pub allow_attach: bool,
    /// Require a worker-launched browser in a private network namespace.
    /// Refuse Lightpanda, Obscura, external attach and remote Scrapling CDP
    /// even when host blocking and route resolution are off. Defaults to false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub require_network_isolation: bool,
    /// Proxies an incognito tab may be opened through
    /// (`browser::sessions::start` with `incognito: true` and `proxy`), as
    /// `scheme://host:port` with scheme `http`, `https`, `socks4` or
    /// `socks5`. A caller-chosen proxy decides where a tab's traffic leaves
    /// from, so the operator lists the ones allowed; empty (the default)
    /// allows none. Its caller must also be named by `proxy_callers`. Entries
    /// carry no credentials. Read per call; a tab already open keeps its
    /// proxy until it closes.
    #[serde(deserialize_with = "proxy_list")]
    pub allowed_proxies: Vec<String>,
    /// Invocation callers allowed to request an incognito per-tab proxy.
    /// Each entry is an exact `caller.worker_name`; an empty list disables
    /// per-tab upstream proxies.
    pub proxy_callers: Vec<String>,
    /// Exact origin plus path prefixes the named callers may request for a
    /// single browser tab. This never changes the host filter's host:port
    /// block; allowed requests are fetched inside the worker and fulfilled.
    pub host_exceptions: BTreeMap<String, Vec<String>>,
    /// Optional function that chooses the route for filtered traffic without
    /// an upstream proxy. It receives `{ host }` and returns an engine, route,
    /// or refusal decision. Calls fail closed when it errors or times out.
    pub route_resolver: Option<String>,
    /// Route every Chromium page through the worker's host network filter.
    /// When true (the default), this refuses loopback, all of `0.0.0.0/8`,
    /// link-local, RFC1918, CGNAT, `192.0.0.0/24`, IPv6 ULA, 6to4, Teredo,
    /// local-use NAT64, exact interface addresses, and each directly
    /// connected IPv4 or IPv6 prefix. IPv4 rules also apply to mapped,
    /// compatible, and well-known NAT64 forms. A routed prefix beyond those
    /// on-link prefixes is not covered unless it is listed in `block_networks`.
    /// The protocol-assignment and local-use NAT64 ranges stay blocked when
    /// this switch is off.
    pub block_host_networks: bool,
    /// Additional IPv4 or IPv6 CIDR prefixes to refuse, even when
    /// `block_host_networks` is off. Use this for routed networks beyond the
    /// host's directly connected prefixes; empty by default. These prefixes
    /// also refuse matching addresses resolved for a Connect hub exception.
    pub block_networks: Vec<String>,
    /// Exact `host:port` destinations allowed through the host network
    /// filter, for operator-controlled stand-ins such as a local test page.
    pub allow_host_networks: Vec<String>,
    /// Native Scrapling compatibility settings. These are isolated from the
    /// interactive browser runtime above.
    pub scrapling: ScraplingConfig,
    /// Internal compatibility projection for routes that have not yet moved
    /// to the private Scrapling runtime. It is populated from `scrapling` and
    /// is deliberately absent from the public configuration schema/wire.
    #[serde(skip)]
    #[schemars(skip)]
    pub allow_loopback: bool,
    /// Internal compatibility projection; see `allow_loopback`.
    #[serde(skip)]
    #[schemars(skip)]
    pub max_bulk_concurrency: u64,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            engine: BrowserEngine::Chromium,
            executable: String::new(),
            chromium_version: None,
            chromium_sha256: None,
            data_dir: "./data/browser".to_string(),
            headless: true,
            allow_unsandboxed_chromium: false,
            max_sessions: 4,
            console_buffer: 500,
            network_buffer: 500,
            viewport_width: 1280,
            viewport_height: 800,
            default_timeout_ms: 30_000,
            max_timeout_ms: 120_000,
            inactive_after_ms: 1_800_000,
            screenshot_quality: 60,
            frame_density: DEFAULT_FRAME_DENSITY,
            live_view_quality: 70,
            allowed_schemes: vec!["http".to_string(), "https".to_string()],
            max_snapshot_nodes: 2_000,
            default_origin_policy: None,
            origin_policies: None,
            allow_history_access: true,
            allow_cookie_import: true,
            allow_attach: false,
            require_network_isolation: false,
            allowed_proxies: Vec::new(),
            proxy_callers: Vec::new(),
            host_exceptions: BTreeMap::new(),
            route_resolver: None,
            block_host_networks: true,
            block_networks: Vec::new(),
            allow_host_networks: Vec::new(),
            scrapling: ScraplingConfig::default(),
            allow_loopback: false,
            max_bulk_concurrency: 5,
        }
    }
}

impl WorkerConfig {
    pub fn json_schema() -> serde_json::Value {
        serde_json::to_value(schemars::schema_for!(WorkerConfig))
            .expect("WorkerConfig schema serializes")
    }

    /// Parse from a JSON object; missing keys fall back to defaults
    /// (`#[serde(default)]`). The configuration worker may store the value
    /// under a `browser` wrapper or flat — accept both.
    pub fn from_json(v: &serde_json::Value) -> Result<WorkerConfig, String> {
        let inner = v.get("browser").unwrap_or(v);
        let mut config: WorkerConfig = serde_json::from_value(inner.clone())
            .map_err(|e| format!("invalid browser config: {e}"))?;
        config.validate()?;
        config.sync_scrapling_projection();
        Ok(config)
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).expect("WorkerConfig serializes")
    }

    pub fn into_shared(mut self) -> SharedConfig {
        self.sync_scrapling_projection();
        Arc::new(ArcSwap::from_pointee(self))
    }

    pub fn validate(&self) -> Result<(), String> {
        self.validate_with_compat_support(scrapling_compat_supported())
    }

    fn validate_with_compat_support(&self, compat_supported: bool) -> Result<(), String> {
        if let Some(version) = &self.chromium_version
            && !valid_chromium_version(version)
        {
            return Err(
                "chromium_version must be a dotted Chrome for Testing version such as `141.0.7390.54`"
                    .to_string(),
            );
        }
        if let Some(sha256) = &self.chromium_sha256
            && !valid_chromium_sha256(sha256)
        {
            return Err("chromium_sha256 must be 64 lowercase hexadecimal characters".to_string());
        }
        if self.scrapling.security_mode == SecurityMode::Compat && !compat_supported {
            return Err(
                "browser.scrapling.security_mode=compat is unsupported on this target; compat requires Tier-1 Linux x86_64 or aarch64"
                    .to_string(),
            );
        }
        for (index, entry) in self.allowed_proxies.iter().enumerate() {
            normalize_proxy(entry).map_err(|e| format!("allowed_proxies[{index}]: {e}"))?;
        }
        for (index, entry) in self.proxy_callers.iter().enumerate() {
            if entry.is_empty() || entry.chars().any(char::is_whitespace) {
                return Err(format!(
                    "proxy_callers[{index}] must be a caller name without whitespace"
                ));
            }
        }
        for (caller, entries) in &self.host_exceptions {
            if caller.is_empty() || caller.chars().any(char::is_whitespace) {
                return Err(
                    "host_exceptions caller keys must be worker names without whitespace"
                        .to_string(),
                );
            }
            if entries.is_empty() {
                return Err("host_exceptions entries must not be empty".to_string());
            }
            let mut normalized = std::collections::BTreeSet::new();
            for entry in entries {
                let rule = HostExceptionRule::parse(entry)
                    .map_err(|e| format!("host_exceptions[{caller}]: {e}"))?;
                if !normalized.insert(rule.as_config_value()) {
                    return Err(format!(
                        "host_exceptions[{caller}] contains a duplicate entry"
                    ));
                }
                if self.allow_host_networks.iter().any(|allowed| {
                    crate::network_filter::normalize_host_port(allowed)
                        .is_ok_and(|allowed| allowed == rule.host_port())
                }) {
                    return Err(
                        "host_exceptions cannot share a destination with allow_host_networks"
                            .to_string(),
                    );
                }
            }
        }
        if !self.host_exceptions.is_empty() && !self.block_host_networks {
            return Err("host_exceptions require block_host_networks: true".to_string());
        }
        if let Some(function_id) = &self.route_resolver
            && (function_id.trim() != function_id
                || function_id.chars().any(char::is_whitespace)
                || !function_id.contains("::"))
        {
            return Err(
                "route_resolver must be a function id such as `routes::resolve` or null"
                    .to_string(),
            );
        }
        for (index, entry) in self.allow_host_networks.iter().enumerate() {
            crate::network_filter::normalize_host_port(entry)
                .map_err(|e| format!("allow_host_networks[{index}]: {e}"))?;
        }
        let mut block_networks = std::collections::BTreeSet::new();
        for (index, entry) in self.block_networks.iter().enumerate() {
            let network = entry
                .parse::<ipnet::IpNet>()
                .map_err(|_| format!("block_networks[{index}] must be a valid IPv4 or IPv6 CIDR"))?
                .trunc();
            if !block_networks.insert(network) {
                return Err(format!(
                    "block_networks contains duplicate prefix `{entry}`"
                ));
            }
        }
        Ok(())
    }

    fn sync_scrapling_projection(&mut self) {
        self.allow_loopback = self.scrapling.allow_loopback;
        self.max_bulk_concurrency = self.scrapling.max_bulk_concurrency;
    }

    /// `frame_density` held to 1..3; anything unusable (NaN) is the default.
    pub fn frame_density(&self) -> f64 {
        if self.frame_density.is_finite() {
            self.frame_density.clamp(1.0, 3.0)
        } else {
            DEFAULT_FRAME_DENSITY
        }
    }

    pub fn live_view_quality(&self) -> i64 {
        self.live_view_quality.clamp(1, 100) as i64
    }

    /// Clamp a caller-supplied timeout to the configured ceiling, defaulting
    /// when omitted.
    pub fn clamp_timeout(&self, requested: Option<u64>) -> u64 {
        requested
            .unwrap_or(self.default_timeout_ms)
            .min(self.max_timeout_ms)
    }
}

fn valid_chromium_version(version: &str) -> bool {
    let components = version.split('.').collect::<Vec<_>>();
    components.len() >= 2
        && components
            .iter()
            .all(|component| !component.is_empty() && component.bytes().all(|b| b.is_ascii_digit()))
}

fn valid_chromium_sha256(sha256: &str) -> bool {
    sha256.len() == 64
        && sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A proxy as Chromium takes it, `scheme://host:port`, from what a caller
/// or the operator wrote: the scheme and host lowercased, the scheme's
/// default port filled in (1080 for SOCKS), so `socks5://Relay` and
/// `socks5://relay:1080` name the same proxy. Refuses credentials, paths,
/// queries and fragments. Errors never repeat the input: a refused value
/// may hold a password.
pub fn normalize_proxy(raw: &str) -> Result<String, String> {
    const SHAPE: &str = "a proxy is scheme://host:port with scheme http, https, socks4 or socks5";
    let parsed = url::Url::parse(raw.trim()).map_err(|_| SHAPE.to_string())?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        "socks4" | "socks5" => 1080,
        _ => return Err(SHAPE.to_string()),
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(
            "proxy credentials are not supported: the browser worker does not answer a proxy's \
             login; use a proxy that needs none"
                .to_string(),
        );
    }
    if !matches!(parsed.path(), "" | "/") || parsed.query().is_some() || parsed.fragment().is_some()
    {
        return Err(SHAPE.to_string());
    }
    let host = match parsed.host() {
        // Only plain host names: Chromium's proxy string treats `;`, `,`
        // and `=` as separators, which a URL host may still contain.
        Some(url::Host::Domain(domain))
            if !domain.is_empty()
                && domain
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) =>
        {
            domain.to_ascii_lowercase()
        }
        Some(url::Host::Ipv4(ip)) => ip.to_string(),
        Some(url::Host::Ipv6(ip)) => format!("[{ip}]"),
        _ => return Err(SHAPE.to_string()),
    };
    let port = parsed.port().unwrap_or(default_port);
    if port == 0 {
        return Err(SHAPE.to_string());
    }
    Ok(format!("{scheme}://{host}:{port}"))
}

/// `allowed_proxies` as a list of strings. Any other shape (a single string, a
/// number, a list holding a non-string) is refused without repeating the value:
/// an entry may carry a password, and the error is logged.
fn proxy_list<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let refused = || {
        serde::de::Error::custom(
            "allowed_proxies must be a list of proxy addresses (scheme://host:port)",
        )
    };
    match value {
        serde_json::Value::Array(items) => items
            .into_iter()
            .map(|item| match item {
                serde_json::Value::String(entry) => Ok(entry),
                _ => Err(refused()),
            })
            .collect(),
        _ => Err(refused()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let c = WorkerConfig::default();
        assert_eq!(c.engine, BrowserEngine::Chromium);
        assert_eq!(c.executable, "");
        assert_eq!(c.chromium_version, None);
        assert_eq!(c.chromium_sha256, None);
        assert_eq!(c.data_dir, "./data/browser");
        assert!(c.headless);
        assert!(!c.allow_unsandboxed_chromium);
        assert_eq!(c.max_sessions, 4);
        assert_eq!(c.console_buffer, 500);
        assert_eq!(c.network_buffer, 500);
        assert_eq!(c.viewport_width, 1280);
        assert_eq!(c.viewport_height, 800);
        assert_eq!(c.live_view_quality(), 70);
        assert_eq!(c.default_timeout_ms, 30_000);
        assert_eq!(c.max_timeout_ms, 120_000);
        assert_eq!(c.inactive_after_ms, 1_800_000);
        assert_eq!(c.screenshot_quality, 60);
        assert_eq!(c.frame_density, 2.0);
        assert_eq!(c.allowed_schemes, vec!["http", "https"]);
        assert!(c.block_host_networks);
        assert!(c.block_networks.is_empty());
        assert!(c.allow_host_networks.is_empty());
        assert!(c.proxy_callers.is_empty());
        assert!(c.host_exceptions.is_empty());
        assert!(c.route_resolver.is_none());
        assert_eq!(c.max_snapshot_nodes, 2_000);
        assert!(c.default_origin_policy.is_none());
        assert!(c.origin_policies.is_none());
        assert!(c.allow_history_access);
        assert!(c.allow_cookie_import);
        assert!(!c.allow_attach);
        assert!(c.allowed_proxies.is_empty());
        assert_eq!(c.scrapling.security_mode, SecurityMode::Safe);
        assert_eq!(c.scrapling.chromium_executable, "");
        assert!(!c.scrapling.allow_loopback);
        assert_eq!(c.scrapling.defaults.impersonate, "chrome");
        assert!(c.scrapling.defaults.headless);
        assert!(!c.scrapling.defaults.network_idle);
        assert_eq!(c.scrapling.defaults.proxy, "");
        assert!(!c.scrapling.defaults.include_html);
        assert_eq!(c.scrapling.max_bulk_concurrency, 5);
        assert_eq!(c.scrapling.max_sessions, 8);
        assert_eq!(c.scrapling.session_idle_timeout_s, 900);
        assert_eq!(
            c.scrapling.adaptive_storage_path,
            "./data/scrapling/elements.db"
        );
        assert_eq!(c.scrapling.adaptive_max_bytes, 268_435_456);
        assert_eq!(c.scrapling.adaptive_quota(), Some(268_435_456));
    }

    #[test]
    fn compat_keeps_the_oracles_unbounded_adaptive_storage() {
        let config = ScraplingConfig {
            security_mode: SecurityMode::Compat,
            ..ScraplingConfig::default()
        };
        assert_eq!(config.adaptive_quota(), None);
    }

    #[test]
    fn json_roundtrip() {
        let c = WorkerConfig {
            headless: false,
            max_sessions: 2,
            ..WorkerConfig::default()
        };
        let back = WorkerConfig::from_json(&c.to_json()).unwrap();
        assert!(!back.headless);
        assert_eq!(back.max_sessions, 2);
    }

    #[test]
    fn chromium_install_pin_accepts_only_versions_and_digests_in_their_wire_shape() {
        let digest = "a".repeat(64);
        let valid = WorkerConfig::from_json(&serde_json::json!({
            "chromium_version": "141.0.7390.54",
            "chromium_sha256": digest,
        }))
        .unwrap();
        assert_eq!(valid.chromium_version.as_deref(), Some("141.0.7390.54"));
        assert_eq!(valid.chromium_sha256.as_deref(), Some(digest.as_str()));

        for version in ["", "141", ".141.0", "141..54", "141.0.7390.x", "../1"] {
            assert!(
                WorkerConfig::from_json(&serde_json::json!({"chromium_version": version})).is_err(),
                "accepted {version:?}"
            );
        }
        for digest in [
            "A".repeat(64),
            "a".repeat(63),
            format!("{}g", "a".repeat(63)),
        ] {
            assert!(
                WorkerConfig::from_json(&serde_json::json!({"chromium_sha256": digest})).is_err()
            );
        }
        assert!(
            WorkerConfig::from_json(&serde_json::json!({"chromium_version": "141.0.7390.54"}))
                .is_ok(),
            "a missing hash is rejected by install, not config parsing"
        );
    }

    #[test]
    fn host_filter_routes_and_proxy_callers_parse_and_validate() {
        let config = WorkerConfig::from_json(&serde_json::json!({
            "block_host_networks": true,
            "block_networks": ["203.0.113.0/24", "2001:db8:1::/64"],
            "allow_host_networks": ["127.0.0.1:43123", "[::1]:43124"],
            "proxy_callers": ["trusted-worker"],
            "allowed_proxies": ["http://relay.example:3128"],
            "route_resolver": "routes::resolve"
        }))
        .unwrap();
        assert!(config.block_host_networks);
        assert_eq!(config.block_networks, ["203.0.113.0/24", "2001:db8:1::/64"]);
        assert_eq!(config.allow_host_networks.len(), 2);
        assert_eq!(config.proxy_callers, ["trusted-worker"]);
        assert_eq!(config.route_resolver.as_deref(), Some("routes::resolve"));

        for invalid in [
            serde_json::json!({"allow_host_networks": ["localhost"]}),
            serde_json::json!({"block_networks": ["203.0.113.1"]}),
            serde_json::json!({"block_networks": ["2001:db8::/129"]}),
            serde_json::json!({"block_networks": ["192.0.2.0/24", "192.0.2.1/24"]}),
            serde_json::json!({"proxy_callers": [" "]}),
            serde_json::json!({"route_resolver": "not-a-function"}),
        ] {
            assert!(WorkerConfig::from_json(&invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn host_exceptions_are_exact_origin_path_prefixes() {
        let config = WorkerConfig::from_json(&serde_json::json!({
            "host_exceptions": {
                "connect": ["https://hub.example.test:3111/connect/"]
            }
        }))
        .unwrap();
        let rule = HostExceptionRule::parse(&config.host_exceptions["connect"][0]).unwrap();
        assert_eq!(rule.origin(), "https://hub.example.test:3111");
        assert_eq!(rule.path_prefix(), "/connect/");
        assert!(rule.allows("https://hub.example.test:3111/connect/start"));
        // An `@` in the path is not userinfo.
        assert!(rule.allows("https://hub.example.test:3111/connect/a@b"));
        assert!(
            rule.allows(
                "https://hub.example.test:3111/connect/callback?code=private&state=private"
            )
        );
        for refused in [
            "https://hub.example.test:3111/connect",
            "https://hub.example.test:3111/mcp",
            "https://hub.example.test:3112/connect/start",
            "https://other.example.test:3111/connect/start",
            "https://hub.example.test:3111/connect/../admin",
            "https://hub.example.test:3111/connect/./x",
            "https://hub.example.test:3111/connect/%2e%2e/admin",
            "https://user@hub.example.test:3111/connect/start",
            "https://@hub.example.test:3111/connect/start",
            "https://:@hub.example.test:3111/connect/start",
            "https:@hub.example.test:3111/connect/start",
            "https\n://hub.example.test:3111/connect/start",
            "https://hub.example.test:3111/con\tnect/start",
            "https:/hub.example.test:3111/connect/start",
            "https://hub.example.test:3111/connect\\..\\connect/start",
            "https://hub.example.test:3111/connect/a\\b",
            "https://hub.example.test.:3111/connect/start",
            "https://hub.example.test:3111/connect%2f..%2fmcp",
        ] {
            assert!(!rule.allows(refused), "{refused}");
        }

        for invalid in [
            "hub.example.test:3111",
            "3111",
            "https://*.example.test/connect/",
            "https://hub.example.test:3111",
            "https://hub.example.test:3111/",
            "https://user:secret@hub.example.test:3111/connect/",
            "https://@hub.example.test:3111/connect/",
            "https:@hub.example.test:3111/connect/",
            "https://hub.example.test.:3111/connect/",
            "https://hub.example.test:3111/connect/\n",
            "\thttps://hub.example.test:3111/connect/",
            "https://hub.example.test:3111/connect/../admin/",
            "https://hub.example.test:3111/connect/%2e%2e/admin/",
            "https://hub.example.test:3111/connect/?query=yes",
            "https://hub.example.test:3111/connect/#fragment",
        ] {
            let error = HostExceptionRule::parse(invalid).unwrap_err();
            assert!(!error.contains("secret"), "{error}");
            assert!(error.contains("exact http(s) origin"), "{error}");
        }
    }

    #[test]
    fn host_exception_config_rejects_filter_bypasses_and_malformed_entries() {
        for invalid in [
            serde_json::json!({
                "host_exceptions": {"connect": ["https://hub.example.test:3111/connect/"]},
                "block_host_networks": false
            }),
            serde_json::json!({
                "host_exceptions": {"connect": ["https://hub.example.test:3111/connect/"]},
                "allow_host_networks": ["hub.example.test:3111"]
            }),
            serde_json::json!({"host_exceptions": {"connect": []}}),
            serde_json::json!({"host_exceptions": {"bad caller": ["https://hub.example.test/connect/"]}}),
            serde_json::json!({"host_exceptions": {"connect": ["http://hub.example.test/connect/", "http://HUB.example.test:80/connect/"]}}),
        ] {
            assert!(WorkerConfig::from_json(&invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn from_json_fills_missing_with_defaults() {
        let v = serde_json::json!({ "max_sessions": 8 });
        let c = WorkerConfig::from_json(&v).unwrap();
        assert_eq!(c.max_sessions, 8);
        assert_eq!(c.console_buffer, 500);
    }

    #[test]
    fn engine_parses_lowercase_and_rejects_unknown() {
        let c = WorkerConfig::from_json(&serde_json::json!({ "engine": "lightpanda" })).unwrap();
        assert_eq!(c.engine, BrowserEngine::Lightpanda);
        assert_eq!(c.to_json()["engine"], "lightpanda");
        let c = WorkerConfig::from_json(&serde_json::json!({ "engine": "obscura" })).unwrap();
        assert_eq!(c.engine, BrowserEngine::Obscura);
        assert_eq!(c.to_json()["engine"], "obscura");
        let error =
            WorkerConfig::from_json(&serde_json::json!({ "engine": "firefox" })).unwrap_err();
        assert!(error.contains("unknown variant `firefox`"), "{error}");
    }

    #[test]
    fn from_json_accepts_wrapped_value() {
        let v = serde_json::json!({ "browser": { "headless": false } });
        let c = WorkerConfig::from_json(&v).unwrap();
        assert!(!c.headless);
    }

    #[test]
    fn from_json_parses_origin_and_surface_policies() {
        let config = WorkerConfig::from_json(&serde_json::json!({
            "default_origin_policy": {"access": "deny"},
            "origin_policies": {
                "example.com": {"access": "allow", "uploads": "deny"}
            },
            "allow_history_access": false,
            "allow_cookie_import": false
        }))
        .unwrap();

        let policy = origin_policy_for(&config, "https://example.com/path");
        assert!(policy.access);
        assert!(!policy.uploads);
        assert!(!config.allow_history_access);
        assert!(!config.allow_cookie_import);
    }

    #[test]
    fn nested_scrapling_values_parse_without_changing_interactive_values() {
        let value = serde_json::json!({
            "browser": {
                "headless": false,
                "max_sessions": 3,
                "scrapling": {
                    "allow_loopback": true,
                    "max_bulk_concurrency": 2,
                    "max_sessions": 7,
                    "session_idle_timeout_s": 45,
                    "adaptive_storage_path": "/tmp/scrapling-test.db",
                    "adaptive_max_bytes": 1024,
                    "defaults": {
                        "impersonate": "firefox",
                        "headless": false,
                        "network_idle": true,
                        "proxy": "http://proxy.test:8080",
                        "include_html": true
                    }
                }
            }
        });

        let config = WorkerConfig::from_json(&value).unwrap();
        assert!(!config.headless);
        assert_eq!(config.max_sessions, 3);
        assert!(config.scrapling.allow_loopback);
        assert_eq!(config.scrapling.max_bulk_concurrency, 2);
        assert_eq!(config.scrapling.max_sessions, 7);
        assert_eq!(config.scrapling.session_idle_timeout_s, 45);
        assert_eq!(
            config.scrapling.adaptive_storage_path,
            "/tmp/scrapling-test.db"
        );
        assert_eq!(config.scrapling.adaptive_max_bytes, 1024);
        assert_eq!(config.scrapling.defaults.impersonate, "firefox");
        assert!(!config.scrapling.defaults.headless);
        assert!(config.scrapling.defaults.network_idle);
        assert_eq!(config.scrapling.defaults.proxy, "http://proxy.test:8080");
        assert!(config.scrapling.defaults.include_html);
        assert!(config.allow_loopback);
        assert_eq!(config.max_bulk_concurrency, 2);
    }

    #[test]
    fn serialized_config_exposes_scrapling_settings_only_in_nested_block() {
        let value = WorkerConfig::default().to_json();
        assert!(value.get("scrapling").is_some());
        assert!(value.get("allow_loopback").is_none());
        assert!(value.get("max_bulk_concurrency").is_none());
    }

    #[test]
    fn startup_snapshot_owns_frozen_session_and_adaptive_values() {
        let mut config = WorkerConfig::default();
        config.scrapling.max_sessions = 6;
        config.scrapling.session_idle_timeout_s = 123;
        config.scrapling.adaptive_storage_path = "/tmp/first.db".to_string();

        let snapshot = config.scrapling.startup_snapshot();
        config.scrapling.max_sessions = 9;
        config.scrapling.session_idle_timeout_s = 456;
        config.scrapling.adaptive_storage_path = "/tmp/second.db".to_string();

        assert_eq!(snapshot.max_sessions, 6);
        assert_eq!(snapshot.session_idle_timeout_s, 123);
        assert_eq!(snapshot.adaptive_storage_path, "/tmp/first.db");
    }

    #[test]
    fn compat_is_explicitly_rejected_when_target_is_not_tier_one() {
        let mut config = WorkerConfig::default();
        config.scrapling.security_mode = SecurityMode::Compat;
        let error = config.validate_with_compat_support(false).unwrap_err();
        assert_eq!(
            error,
            "browser.scrapling.security_mode=compat is unsupported on this target; compat requires Tier-1 Linux x86_64 or aarch64"
        );
    }

    #[test]
    fn compat_validation_tracks_the_compiled_target() {
        let result = WorkerConfig::from_json(&serde_json::json!({
            "scrapling": {"security_mode": "compat"}
        }));
        if scrapling_compat_supported() {
            assert_eq!(
                result.unwrap().scrapling.security_mode,
                SecurityMode::Compat
            );
        } else {
            assert_eq!(
                result.unwrap_err(),
                "browser.scrapling.security_mode=compat is unsupported on this target; compat requires Tier-1 Linux x86_64 or aarch64"
            );
        }
    }

    #[test]
    fn safe_mode_is_accepted_on_every_target() {
        WorkerConfig::default()
            .validate_with_compat_support(false)
            .unwrap();
    }

    #[test]
    fn unknown_security_mode_is_rejected() {
        let error = WorkerConfig::from_json(&serde_json::json!({
            "scrapling": {"security_mode": "unsafe"}
        }))
        .unwrap_err();
        assert!(error.contains("unknown variant `unsafe`"), "{error}");
    }

    #[test]
    fn frame_density_parses_and_is_held_to_one_through_three() {
        let c = WorkerConfig::from_json(&serde_json::json!({ "frame_density": 2 })).unwrap();
        assert_eq!(c.frame_density(), 2.0);
        let c = WorkerConfig::from_json(&serde_json::json!({ "frame_density": 9.5 })).unwrap();
        assert_eq!(c.frame_density(), 3.0);
        let c = WorkerConfig::from_json(&serde_json::json!({ "frame_density": 0.25 })).unwrap();
        assert_eq!(c.frame_density(), 1.0);
        let c = WorkerConfig::from_json(&serde_json::json!({ "frame_density": 1 })).unwrap();
        assert_eq!(c.frame_density(), 1.0);
        let c = WorkerConfig::from_json(&serde_json::json!({})).unwrap();
        assert_eq!(c.frame_density(), 2.0);
        let c = WorkerConfig {
            frame_density: f64::NAN,
            ..WorkerConfig::default()
        };
        assert_eq!(c.frame_density(), 2.0);
    }

    #[test]
    fn clamp_timeout_defaults_and_ceils() {
        let c = WorkerConfig::default();
        assert_eq!(c.clamp_timeout(None), 30_000);
        assert_eq!(c.clamp_timeout(Some(5_000)), 5_000);
        assert_eq!(c.clamp_timeout(Some(600_000)), 120_000);
    }

    fn policy(access: OriginPolicyDecision) -> OriginPolicy {
        OriginPolicy {
            access: Some(access),
            ..OriginPolicy::default()
        }
    }

    #[test]
    fn origin_policy_exact_origin_precedes_host_and_default() {
        let config = WorkerConfig {
            default_origin_policy: Some(policy(OriginPolicyDecision::Deny)),
            origin_policies: Some(BTreeMap::from([
                (
                    "app.example.com".to_string(),
                    policy(OriginPolicyDecision::Deny),
                ),
                (
                    "https://app.example.com:8443".to_string(),
                    policy(OriginPolicyDecision::Allow),
                ),
            ])),
            ..WorkerConfig::default()
        };

        assert!(origin_policy_for(&config, "https://app.example.com:8443/a").access);
        assert!(!origin_policy_for(&config, "https://app.example.com/a").access);
        assert!(!origin_policy_for(&config, "https://other.example.com/a").access);
    }

    #[test]
    fn origin_policy_exact_origin_includes_port_and_scheme() {
        let config = WorkerConfig {
            origin_policies: Some(BTreeMap::from([(
                "https://app.example.com:8443".to_string(),
                policy(OriginPolicyDecision::Deny),
            )])),
            ..WorkerConfig::default()
        };

        assert!(!origin_policy_for(&config, "https://app.example.com:8443/a").access);
        assert!(origin_policy_for(&config, "https://app.example.com/a").access);
        assert!(origin_policy_for(&config, "http://app.example.com:8443/a").access);
    }

    #[test]
    fn origin_policy_bare_host_matches_any_scheme_or_port() {
        let config = WorkerConfig {
            origin_policies: Some(BTreeMap::from([(
                "app.example.com".to_string(),
                policy(OriginPolicyDecision::Deny),
            )])),
            ..WorkerConfig::default()
        };

        assert!(!origin_policy_for(&config, "https://app.example.com/a").access);
        assert!(!origin_policy_for(&config, "http://app.example.com:8080/a").access);
    }

    #[test]
    fn origin_policy_bare_host_is_case_insensitive() {
        let config = WorkerConfig {
            origin_policies: Some(BTreeMap::from([(
                "App.Example.com".to_string(),
                policy(OriginPolicyDecision::Deny),
            )])),
            ..WorkerConfig::default()
        };

        assert!(!origin_policy_for(&config, "https://app.example.com/a").access);
    }

    #[test]
    fn origin_policy_origin_drops_an_explicit_default_port() {
        let config = WorkerConfig {
            origin_policies: Some(BTreeMap::from([(
                "https://app.example.com:443".to_string(),
                policy(OriginPolicyDecision::Deny),
            )])),
            ..WorkerConfig::default()
        };

        assert!(!origin_policy_for(&config, "https://app.example.com/a").access);
    }

    #[test]
    fn origin_policy_unparseable_url_falls_back_to_default() {
        let config = WorkerConfig {
            default_origin_policy: Some(OriginPolicy {
                uploads: Some(OriginPolicyDecision::Deny),
                ..OriginPolicy::default()
            }),
            origin_policies: Some(BTreeMap::from([(
                "not a url".to_string(),
                OriginPolicy::default(),
            )])),
            ..WorkerConfig::default()
        };

        let resolved = origin_policy_for(&config, "not a url");
        assert!(resolved.access);
        assert!(resolved.downloads);
        assert!(!resolved.uploads);
        assert!(resolved.scripting);
    }

    #[test]
    fn omitted_policy_fields_default_to_allow() {
        let config = WorkerConfig {
            default_origin_policy: Some(OriginPolicy {
                access: Some(OriginPolicyDecision::Deny),
                ..OriginPolicy::default()
            }),
            ..WorkerConfig::default()
        };

        assert_eq!(
            origin_policy_for(&config, "https://example.com"),
            ResolvedOriginPolicy {
                access: false,
                downloads: true,
                uploads: true,
                scripting: true,
            }
        );
    }

    #[test]
    fn schema_lists_fields() {
        let s = WorkerConfig::json_schema();
        let props = &s["properties"];
        assert!(props.get("engine").is_some());
        assert!(props.get("executable").is_some());
        assert_eq!(props["chromium_version"]["pattern"], "^[0-9]+(\\.[0-9]+)+$");
        assert_eq!(props["chromium_sha256"]["pattern"], "^[0-9a-f]{64}$");
        assert!(props.get("headless").is_some());
        assert_eq!(props["frame_density"]["minimum"], 1.0);
        assert_eq!(props["frame_density"]["maximum"], 3.0);
        assert_eq!(props["frame_density"]["default"], 2.0);
        assert!(
            props["frame_density"]["description"]
                .as_str()
                .is_some_and(|d| d.contains("set 1"))
        );
        assert!(props.get("allowed_schemes").is_some());
        assert!(
            props["allowed_schemes"]["description"]
                .as_str()
                .is_some_and(
                    |description| description.contains("Defaults to `http` and `https`")
                        && description.contains("`file` must be listed explicitly")
                )
        );
        assert!(props.get("block_host_networks").is_some());
        assert!(props.get("block_networks").is_some());
        assert!(props.get("allow_host_networks").is_some());
        assert!(props.get("proxy_callers").is_some());
        assert!(props.get("host_exceptions").is_some());
        assert!(props.get("route_resolver").is_some());
        assert!(props.get("default_origin_policy").is_some());
        assert!(props.get("origin_policies").is_some());
        assert!(props.get("allow_history_access").is_some());
        assert!(props.get("allow_cookie_import").is_some());
        let scrapling = &props["scrapling"];
        assert_eq!(
            scrapling["default"],
            serde_json::to_value(WorkerConfig::default().scrapling).unwrap()
        );
        assert_eq!(
            scrapling["allOf"][0]["$ref"],
            "#/definitions/ScraplingConfig"
        );
        let scrapling_properties = &s["definitions"]["ScraplingConfig"]["properties"];
        let names: std::collections::BTreeSet<_> = scrapling_properties
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            names,
            std::collections::BTreeSet::from([
                "adaptive_max_bytes",
                "adaptive_storage_path",
                "allow_loopback",
                "chromium_executable",
                "defaults",
                "inject_guidance",
                "max_bulk_concurrency",
                "max_sessions",
                "security_mode",
                "session_idle_timeout_s",
            ])
        );
        assert!(props.get("allow_loopback").is_none());
        assert!(props.get("max_bulk_concurrency").is_none());
    }

    #[test]
    fn proxies_normalize_to_scheme_host_port() {
        assert_eq!(
            normalize_proxy("socks5://127.0.0.1:1080").unwrap(),
            "socks5://127.0.0.1:1080"
        );
        assert_eq!(
            normalize_proxy(" SOCKS5://Relay.Example ").unwrap(),
            "socks5://relay.example:1080"
        );
        assert_eq!(
            normalize_proxy("http://proxy.example/").unwrap(),
            "http://proxy.example:80"
        );
        assert_eq!(
            normalize_proxy("https://proxy.example:8443").unwrap(),
            "https://proxy.example:8443"
        );
        assert_eq!(
            normalize_proxy("socks4://[::1]:9050").unwrap(),
            "socks4://[::1]:9050"
        );
    }

    #[test]
    fn proxies_refuse_other_shapes_without_echoing_them() {
        for bad in [
            "",
            "relay.example:1080",
            "ftp://relay.example:21",
            "socks5://relay.example:1080/path",
            "http://proxy.example:3128?x=1",
            "http://proxy.example:3128#f",
            "socks5://:1080",
            "http://a;b:3128",
            "http://a=b,c:3128",
            "socks5://relay.example:0",
        ] {
            assert!(normalize_proxy(bad).is_err(), "{bad} should be refused");
        }
        for with_login in [
            "http://user:s3cret@proxy.example:3128",
            "socks5://s3cret@relay.example:1080",
            "http://:s3cret@proxy.example:3128",
        ] {
            let error = normalize_proxy(with_login).unwrap_err();
            assert!(error.contains("credentials"), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
    }

    #[test]
    fn allowed_proxies_are_checked_when_config_loads() {
        let ok = WorkerConfig::from_json(&serde_json::json!({
            "allowed_proxies": ["socks5://127.0.0.1:1080", "http://proxy.example:3128"]
        }))
        .unwrap();
        assert_eq!(ok.allowed_proxies.len(), 2);
        let error = WorkerConfig::from_json(&serde_json::json!({
            "allowed_proxies": ["socks5://127.0.0.1:1080", "http://user:s3cret@proxy.example:3128"]
        }))
        .unwrap_err();
        assert!(error.contains("allowed_proxies[1]"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }

    #[test]
    fn a_proxy_list_of_another_shape_is_refused_without_its_value() {
        for raw in [
            serde_json::json!({ "allowed_proxies": "socks5://user:hunter2@127.0.0.1:1080" }),
            serde_json::json!({ "allowed_proxies": ["socks5://127.0.0.1:1080", 7] }),
        ] {
            let error = serde_json::from_value::<WorkerConfig>(raw)
                .unwrap_err()
                .to_string();
            assert!(error.contains("allowed_proxies must be a list"), "{error}");
            assert!(!error.contains("hunter2"), "{error}");
        }
        let listed: WorkerConfig = serde_json::from_value(
            serde_json::json!({ "allowed_proxies": ["socks5://127.0.0.1:1080"] }),
        )
        .unwrap();
        assert_eq!(
            listed.allowed_proxies,
            vec!["socks5://127.0.0.1:1080".to_string()]
        );
    }
}
