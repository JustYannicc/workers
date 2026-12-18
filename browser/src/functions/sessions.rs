//! `browser::sessions::start` / `list` / `stop` — tab lifecycle. A session is
//! a tab in the worker's browser: it stays open until stopped (or until its
//! optional `ttl_ms` elapses), sleeps after `inactive_after_ms` unused and
//! unwatched, and wakes on the next call.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::{HostExceptionRule, WorkerConfig, normalize_proxy};
use crate::session::{HostException, TabProxy, proxy_engine_check};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StartInput {
    /// URL to open immediately. Omit to start on about:blank.
    #[serde(default)]
    pub url: Option<String>,
    /// Force a visible window, overriding the configured `headless` default.
    /// Applies when this call launches the browser process; a browser that
    /// is already running keeps its mode.
    #[serde(default)]
    pub headful: Option<bool>,
    /// Inspection-only session for its whole lifetime: act, evaluate, execute
    /// and styles::write are rejected; navigation and reads work.
    #[serde(default)]
    pub read_only: Option<bool>,
    /// INCOGNITO TAB. Opens the tab in a private browser context: it shares
    /// no cookies, logins, or storage with the regular tabs, nothing it does
    /// is saved to disk (no cookies, no history, no tab record), it does not
    /// come back after a restart, and inactivity closes it for good instead
    /// of putting it to sleep. Everything lives in memory for as long as the
    /// tab does. Use it for logins you do not want kept, or to see a site
    /// signed out.
    #[serde(default)]
    pub incognito: Option<bool>,
    /// Incognito only: chain this tab's traffic through an upstream proxy,
    /// `scheme://host:port` with scheme http, https, socks4 or socks5. The
    /// worker's filter still checks the destination and pins its address.
    /// Proxies with credentials are refused. The engine-stamped caller must
    /// appear in `proxy_callers`, and the proxy must appear in
    /// `allowed_proxies`; both lists are empty by default. Other tabs keep
    /// their own route.
    #[serde(default)]
    pub proxy: Option<String>,
    /// With `proxy` only: hosts that skip the upstream proxy, in Chromium's
    /// bypass-list syntax (hosts and patterns separated by `;` or `,`, e.g.
    /// `*.internal.example;192.0.2.0/24`). Requests still pass through the
    /// worker's filter.
    #[serde(default)]
    pub proxy_bypass: Option<String>,
    /// Optional lifetime in milliseconds: the tab closes on its own this
    /// long after it opened, even while in use. Omit for a tab that stays
    /// until stopped (what the console does).
    #[serde(default)]
    pub ttl_ms: Option<u64>,
    /// Per-tab exception to the host-network block. Every entry must match
    /// this caller's operator-configured `host_exceptions` list.
    #[serde(default)]
    pub allow: Option<Vec<String>>,
    /// Whether consoles pop a live preview of the new tab (default true).
    /// The console's own tab controls pass `false`: the page that opened
    /// the tab already shows it, in every console window. Agents leave it.
    #[serde(default)]
    pub preview: Option<bool>,
}

/// A worker-only, read-only preflight for a host exception. Agents should
/// use `browser::sessions::start`; this function opens no tab.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct CanStartInput {
    /// Worker-only: the exact host exception prefixes the worker plans to
    /// pass to `browser::sessions::start`; this is not for agents.
    pub allow: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CanStartOutput {
    /// Whether the invocation caller is configured for every exact entry.
    pub granted: bool,
    /// The number of exception tabs a successful start can open.
    #[schemars(range(min = 1, max = 1))]
    pub exception_tabs: u8,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StartOutput {
    /// Pass this to every other browser function.
    pub session_id: String,
    pub url: String,
    pub headless: bool,
    pub read_only: bool,
    /// True for a private tab; see `incognito` on the request.
    pub incognito: bool,
    /// True when the requested url's load event did not fire inside the
    /// default navigation timeout; the tab is open and the page may still be
    /// usable; snapshot to check.
    pub timed_out: bool,
    /// Chromium's error text when the requested url did not load and the tab
    /// shows the browser's error page instead (a network failure, or an
    /// empty HTTP error response such as a 400). Absent when the page came
    /// up. The tab is open either way.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListInput {}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SessionInfo {
    pub session_id: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The page's icon for a tab strip: a `data:` URL, or the icon's
    /// http(s) URL when the page could not hand the bytes over. Absent when
    /// the page has none (or has not reported it yet).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
    pub headless: bool,
    pub read_only: bool,
    /// Private tab: nothing persisted, closes instead of sleeping.
    pub incognito: bool,
    /// True when this tab has a caller-scoped host-network exception.
    pub host_exception: bool,
    /// The only worker allowed to use a tab with a host exception.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_exception_starter: Option<String>,
    /// True while the tab has its page open. A sleeping tab (false) is
    /// listed and usable; the next call on it reopens the page at `url`.
    pub active: bool,
    /// Lifetime the tab was opened with, when any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl_ms: Option<u64>,
    pub created_ms: i64,
    pub last_used_ms: i64,
    /// Console entries captured since the page opened; 0 while asleep.
    pub console_entries: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListOutput {
    pub sessions: Vec<SessionInfo>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct StopInput {
    /// Tab to close. Closing an unknown or already-closed id succeeds.
    pub session_id: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StopOutput {
    pub ok: bool,
    /// False when the session was already gone.
    pub was_running: bool,
}

/// The proxy a `sessions::start` call asked for, checked: only an incognito
/// tab takes one (a regular tab shares the profile and network path of every
/// other regular tab), only on Chromium, and only one the operator listed in
/// `allowed_proxies`; the invocation's engine-stamped caller must also be in
/// `proxy_callers`. A `proxy` that is present but blank (an empty
/// configuration variable) is refused, never read as no proxy: the tab would
/// otherwise open on the host's own network. Errors never repeat a refused
/// value, which may carry a password.
pub fn check_proxy(
    cfg: &WorkerConfig,
    incognito: bool,
    proxy: Option<&str>,
    bypass: Option<&str>,
    caller: Option<&str>,
) -> Result<Option<TabProxy>, String> {
    if proxy.is_some_and(|p| p.trim().is_empty()) {
        return Err(
            "proxy is empty; leave it out to use the browser's own network, or name a proxy \
             from allowed_proxies"
                .to_string(),
        );
    }
    let proxy = proxy.map(str::trim);
    let bypass = bypass.map(str::trim).filter(|b| !b.is_empty());
    let Some(proxy) = proxy else {
        if bypass.is_some() {
            return Err("proxy_bypass applies only together with proxy".to_string());
        }
        return Ok(None);
    };
    if !incognito {
        return Err(
            "proxy applies only to an incognito tab; pass incognito: true (regular tabs share \
             one profile and one network path)"
                .to_string(),
        );
    }
    if caller.is_none_or(|caller| !cfg.proxy_callers.iter().any(|entry| entry == caller)) {
        return Err(
            "per-tab proxies require the invocation caller to be listed in `proxy_callers`"
                .to_string(),
        );
    }
    if cfg.allowed_proxies.is_empty() {
        return Err(
            "per-tab proxies are disabled; list the proxies tabs may use in `allowed_proxies` \
             in the browser worker config"
                .to_string(),
        );
    }
    proxy_engine_check(cfg.engine)?;
    let server = normalize_proxy(proxy)?;
    let allowed = cfg
        .allowed_proxies
        .iter()
        .any(|entry| normalize_proxy(entry).is_ok_and(|entry| entry == server));
    if !allowed {
        return Err(format!("proxy {server} is not in `allowed_proxies`"));
    }
    if let Some(bypass) = bypass
        && bypass.chars().any(char::is_control)
    {
        return Err("proxy_bypass must not contain control characters".to_string());
    }
    Ok(Some(TabProxy {
        server,
        bypass: bypass.map(str::to_string),
    }))
}

/// Scheme allowlist check shared by `sessions::start` and `navigate`.
pub fn check_scheme(cfg: &WorkerConfig, raw_url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(raw_url).map_err(|e| format!("invalid url: {e}"))?;
    let scheme = parsed.scheme();
    if cfg.allowed_schemes.iter().any(|s| s == scheme) {
        Ok(())
    } else {
        Err(format!(
            "scheme '{scheme}' is not allowed (allowed: {})",
            cfg.allowed_schemes.join(", ")
        ))
    }
}

pub const HOST_EXCEPTION_CALLER_ERROR: &str =
    "per-tab host exceptions require the invocation caller to be listed in `host_exceptions`";
pub const HOST_EXCEPTION_ALLOW_ERROR: &str =
    "allow entry is not listed for the invocation caller in `host_exceptions`";

/// Check the invocation's per-tab grant against the operator's caller list.
/// All errors are generic: refused values can contain credentials.
pub fn check_host_exception(
    cfg: &WorkerConfig,
    allow: Option<&[String]>,
    caller: Option<&str>,
) -> Result<Option<HostException>, String> {
    let Some(entries) = allow else {
        return Ok(None);
    };
    let Some(caller) = caller.filter(|caller| cfg.host_exceptions.contains_key(*caller)) else {
        return Err(HOST_EXCEPTION_CALLER_ERROR.to_string());
    };
    if entries.is_empty() {
        return Err("allow must contain at least one host exception path prefix".to_string());
    }

    let configured = cfg
        .host_exceptions
        .get(caller)
        .expect("caller checked against host_exceptions")
        .iter()
        .map(|entry| HostExceptionRule::parse(entry))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "browser host_exceptions config is invalid".to_string())?;
    let mut rules = Vec::with_capacity(entries.len());
    for entry in entries {
        let rule = HostExceptionRule::parse(entry).map_err(|_| {
            "allow entries must be exact origin plus slash-terminated path prefixes".to_string()
        })?;
        if !configured.iter().any(|allowed| allowed == &rule) {
            return Err(HOST_EXCEPTION_ALLOW_ERROR.to_string());
        }
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    Ok(Some(HostException {
        starter: caller.to_string(),
        rules,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::BrowserEngine;

    #[test]
    fn scheme_allowlist() {
        let cfg = WorkerConfig::default();
        assert!(check_scheme(&cfg, "http://localhost:3000").is_ok());
        assert!(check_scheme(&cfg, "https://example.com/a?b=c").is_ok());
        // `file` ships enabled so a local document can be rendered.
        assert!(check_scheme(&cfg, "file:///tmp/report.pdf").is_ok());
        assert!(check_scheme(&cfg, "chrome://settings").is_err());
        assert!(check_scheme(&cfg, "not a url").is_err());
    }

    /// The list is what gates navigation, so an operator narrowing it has to
    /// actually close the door — including on the scheme that now ships open.
    #[test]
    fn a_narrowed_list_still_refuses_what_it_drops() {
        let cfg = WorkerConfig {
            allowed_schemes: vec!["https".to_string()],
            ..WorkerConfig::default()
        };
        assert!(check_scheme(&cfg, "https://example.com").is_ok());
        assert!(check_scheme(&cfg, "file:///etc/passwd").is_err());
        assert!(check_scheme(&cfg, "http://example.com").is_err());
    }

    fn with_proxies(list: &[&str]) -> WorkerConfig {
        WorkerConfig {
            allowed_proxies: list.iter().map(|p| p.to_string()).collect(),
            proxy_callers: vec!["test-caller".to_string()],
            ..WorkerConfig::default()
        }
    }

    fn check_as(
        cfg: &WorkerConfig,
        incognito: bool,
        proxy: Option<&str>,
        bypass: Option<&str>,
    ) -> Result<Option<TabProxy>, String> {
        check_proxy(cfg, incognito, proxy, bypass, Some("test-caller"))
    }

    #[test]
    fn no_proxy_is_no_proxy() {
        let cfg = WorkerConfig::default();
        assert_eq!(check_as(&cfg, false, None, None), Ok(None));
        assert_eq!(check_as(&cfg, true, None, None), Ok(None));
    }

    #[test]
    fn a_blank_proxy_is_refused_not_read_as_none() {
        // An empty configuration variable must not open the tab on the host's network.
        let cfg = with_proxies(&["socks5://127.0.0.1:1080"]);
        for blank in ["", "  "] {
            for incognito in [true, false] {
                let error = check_as(&cfg, incognito, Some(blank), None).unwrap_err();
                assert!(error.starts_with("proxy is empty"), "{error}");
            }
        }
    }

    #[test]
    fn a_listed_proxy_opens_an_incognito_tab_through_it() {
        let cfg = with_proxies(&["socks5://127.0.0.1:1080", "http://proxy.example:3128"]);
        assert_eq!(
            check_as(&cfg, true, Some("SOCKS5://127.0.0.1"), None),
            Ok(Some(TabProxy {
                server: "socks5://127.0.0.1:1080".to_string(),
                bypass: None,
            }))
        );
        assert_eq!(
            check_as(
                &cfg,
                true,
                Some("http://proxy.example:3128"),
                Some("*.internal.example;192.0.2.0/24")
            ),
            Ok(Some(TabProxy {
                server: "http://proxy.example:3128".to_string(),
                bypass: Some("*.internal.example;192.0.2.0/24".to_string()),
            }))
        );
    }

    #[test]
    fn a_regular_tab_refuses_a_proxy() {
        let cfg = with_proxies(&["socks5://127.0.0.1:1080"]);
        let error = check_as(&cfg, false, Some("socks5://127.0.0.1:1080"), None).unwrap_err();
        assert!(error.contains("incognito: true"), "{error}");
    }

    #[test]
    fn proxies_are_refused_until_the_operator_lists_them() {
        let caller_allowed = WorkerConfig {
            proxy_callers: vec!["test-caller".to_string()],
            ..WorkerConfig::default()
        };
        let error =
            check_as(&caller_allowed, true, Some("socks5://127.0.0.1:1080"), None).unwrap_err();
        assert!(error.contains("allowed_proxies"), "{error}");

        let cfg = with_proxies(&["socks5://127.0.0.1:1080"]);
        for other in [
            "socks5://127.0.0.1:1081",
            "socks4://127.0.0.1:1080",
            "http://127.0.0.1:1080",
            "socks5://relay.example:1080",
        ] {
            let error = check_as(&cfg, true, Some(other), None).unwrap_err();
            assert!(
                error.contains("not in `allowed_proxies`"),
                "{other}: {error}"
            );
        }
    }

    #[test]
    fn a_proxy_requires_a_listed_invocation_caller() {
        let cfg = with_proxies(&["socks5://127.0.0.1:1080"]);
        for caller in [None, Some("other-worker")] {
            let error =
                check_proxy(&cfg, true, Some("socks5://127.0.0.1:1080"), None, caller).unwrap_err();
            assert!(error.contains("`proxy_callers`"), "{error}");
        }
        assert!(
            check_proxy(
                &cfg,
                true,
                Some("socks5://127.0.0.1:1080"),
                None,
                Some("test-caller"),
            )
            .is_ok()
        );
    }

    #[test]
    fn a_proxy_with_credentials_is_refused_without_repeating_them() {
        let cfg = with_proxies(&["http://proxy.example:3128"]);
        let error = check_as(
            &cfg,
            true,
            Some("http://user:s3cret@proxy.example:3128"),
            None,
        )
        .unwrap_err();
        assert!(error.contains("credentials"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }

    #[test]
    fn a_host_exception_needs_an_operator_listed_caller_and_exact_entry() {
        let allow = vec!["https://hub.example.test:3111/connect/".to_string()];
        let cfg = WorkerConfig {
            host_exceptions: std::collections::BTreeMap::from([(
                "connect".to_string(),
                allow.clone(),
            )]),
            ..WorkerConfig::default()
        };
        assert_eq!(
            check_host_exception(&cfg, Some(&allow), None).unwrap_err(),
            HOST_EXCEPTION_CALLER_ERROR
        );
        assert_eq!(
            check_host_exception(&cfg, Some(&allow), Some("agent")).unwrap_err(),
            HOST_EXCEPTION_CALLER_ERROR
        );
        assert_eq!(
            check_host_exception(
                &cfg,
                Some(&["https://hub.example.test:3111/mcp/".to_string()]),
                Some("connect"),
            )
            .unwrap_err(),
            HOST_EXCEPTION_ALLOW_ERROR
        );
        assert!(
            check_host_exception(&cfg, None, Some("agent"))
                .unwrap()
                .is_none()
        );
        let exception = check_host_exception(&cfg, Some(&allow), Some("connect")).unwrap();
        assert_eq!(exception.unwrap().starter, "connect");
    }

    #[test]
    fn bypass_needs_a_proxy_and_plain_text() {
        let cfg = with_proxies(&["socks5://127.0.0.1:1080"]);
        let error = check_as(&cfg, true, None, Some("*.example")).unwrap_err();
        assert!(error.contains("proxy_bypass"), "{error}");
        let error = check_as(
            &cfg,
            true,
            Some("socks5://127.0.0.1:1080"),
            Some("a.example\nb.example"),
        )
        .unwrap_err();
        assert!(error.contains("control characters"), "{error}");
    }

    #[test]
    fn other_engines_refuse_a_proxy() {
        let cfg = WorkerConfig {
            engine: BrowserEngine::Lightpanda,
            ..with_proxies(&["socks5://127.0.0.1:1080"])
        };
        let error = check_as(&cfg, true, Some("socks5://127.0.0.1:1080"), None).unwrap_err();
        assert!(error.contains("chromium engine"), "{error}");
    }
}
