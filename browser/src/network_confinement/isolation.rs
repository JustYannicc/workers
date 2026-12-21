//! Admission policy for browsers outside the worker's network namespace.
//! A local Chromium still has to pass the launcher's confinement checks.

use crate::config::{BrowserEngine, WorkerConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IsolationRefusal {
    Engine(BrowserEngine),
    Attach,
    ScraplingCdp,
}

impl std::fmt::Display for IsolationRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = match self {
            Self::Engine(engine) => engine.as_str(),
            Self::Attach => "external browser attach",
            Self::ScraplingCdp => "Scrapling remote cdp_url",
        };
        write!(f, "isolation required: {path} is refused")
    }
}

impl std::error::Error for IsolationRefusal {}

// The session and Scrapling APIs return strings to the worker's handler boundary.
impl From<IsolationRefusal> for String {
    fn from(error: IsolationRefusal) -> Self {
        error.to_string()
    }
}

impl WorkerConfig {
    pub(crate) fn check_engine(&self, engine: BrowserEngine) -> Result<(), IsolationRefusal> {
        if self.require_network_isolation && engine.is_spawned_server() {
            return Err(IsolationRefusal::Engine(engine));
        }
        Ok(())
    }

    // Reloading the engine setting does not change an already running process.
    pub(crate) fn check_interactive(
        &self,
        running: Option<BrowserEngine>,
    ) -> Result<(), IsolationRefusal> {
        self.check_engine(self.engine)?;
        if let Some(engine) = running {
            self.check_engine(engine)?;
        }
        Ok(())
    }

    pub(crate) fn check_attach_isolation(&self) -> Result<(), IsolationRefusal> {
        if self.require_network_isolation {
            return Err(IsolationRefusal::Attach);
        }
        Ok(())
    }

    pub(crate) fn check_scrapling_isolation(&self, remote: bool) -> Result<(), IsolationRefusal> {
        if self.require_network_isolation && remote {
            return Err(IsolationRefusal::ScraplingCdp);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SecurityMode;
    use crate::scrapling::raw_browser::RawBrowserOptions;
    use serde_json::json;

    #[test]
    fn isolation_is_opt_in_and_preserves_the_default_seed() {
        let default = WorkerConfig::from_json(&json!({})).unwrap();
        let off = WorkerConfig::from_json(&json!({"require_network_isolation": false})).unwrap();
        assert_eq!(default, off);
        assert!(!default.require_network_isolation);
        assert!(off.to_json().get("require_network_isolation").is_none());
        let on = WorkerConfig::from_json(&json!({"browser": {"require_network_isolation": true}}))
            .unwrap();
        assert!(on.require_network_isolation);
        assert_eq!(on.to_json()["require_network_isolation"], true);
        assert_eq!(
            WorkerConfig::json_schema()["properties"]["require_network_isolation"]["type"],
            "boolean"
        );
    }

    #[test]
    fn launch_and_reuse_check_both_configured_and_running_engines() {
        use BrowserEngine::{Chromium, Lightpanda, Obscura};
        for required in [false, true] {
            let config = WorkerConfig {
                require_network_isolation: required,
                block_host_networks: false,
                ..WorkerConfig::default()
            };
            assert_eq!(config.check_interactive(None), Ok(()));
            assert_eq!(config.check_interactive(Some(Chromium)), Ok(()));
            for engine in [Lightpanda, Obscura] {
                let expected = if required {
                    Err(IsolationRefusal::Engine(engine))
                } else {
                    Ok(())
                };
                assert_eq!(config.check_interactive(Some(engine)), expected);
                let selected = WorkerConfig {
                    engine,
                    ..config.clone()
                };
                assert_eq!(selected.check_interactive(None), expected);
                assert_eq!(selected.check_interactive(Some(engine)), expected);
                assert_eq!(selected.check_interactive(Some(Chromium)), expected);
            }
        }
    }

    #[test]
    fn only_remote_scrapling_is_refused_even_in_compat_mode() {
        let remote = RawBrowserOptions::from_payload(&json!({"cdp_url":"ws://browser"})).unwrap();
        let local = RawBrowserOptions::from_payload(&json!({"cdp_url":""})).unwrap();
        let mut config = WorkerConfig {
            block_host_networks: false,
            ..WorkerConfig::default()
        };
        config.scrapling.security_mode = SecurityMode::Compat;
        remote
            .validate_policy(config.scrapling.security_mode)
            .unwrap();
        remote.validate_host_filter(&config).unwrap();
        config.require_network_isolation = true;
        local.validate_host_filter(&config).unwrap();
        assert_eq!(
            remote.validate_host_filter(&config).unwrap_err(),
            "isolation required: Scrapling remote cdp_url is refused"
        );
    }
}
