//! `browser::chromium::status` and `browser::chromium::install`: whether this
//! machine has a Chromium the worker can launch, and getting one when it does
//! not. The install itself lives in [`crate::chromium::install`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::chromium::install::InstallProgress;
use crate::chromium::{self, Source};
use crate::config::WorkerConfig;
use crate::network_confinement::NetworkConfinement;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ChromiumStatusInput {}

/// Whether `browser::chromium::install` can download a Chromium here.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct InstallSupport {
    /// A Chrome for Testing build exists for this platform.
    pub supported: bool,
    /// Chrome for Testing platform: `linux64`, `linux-arm64`, `mac-arm64`,
    /// `mac-x64`, or `win64`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// Where the download is kept (`III_BROWSER_CACHE_DIR`, else
    /// `${XDG_CACHE_HOME:-~/.cache}/iii/browser`, plus `/chrome`).
    pub dir: String,
    /// Roughly how big the download is.
    pub approx_download_mb: u64,
    /// Why there is no download here (unsupported platforms).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChromiumStatusOutput {
    /// A Chromium the worker can launch exists.
    pub found: bool,
    /// The binary sessions launch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// `<binary> --version`, first line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Configured Chrome for Testing install pin, independent of the binary
    /// selected by the executable resolver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configured_version: Option<String>,
    /// Configured SHA-256 of the platform archive for that pin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configured_sha256: Option<String>,
    /// SHA-256 recorded for the managed Chrome for Testing install, when one is present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_sha256: Option<String>,
    /// The running Chromium's network namespace, or the failed confinement check.
    /// An idle browser reports `not running`.
    pub network_confinement: NetworkConfinement,
    /// Where it came from: `configured`, `env`, `system`, `managed` (the
    /// download), `playwright`, or `puppeteer`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// Sandbox for the next interactive launch. Absent if Chromium is
    /// missing or the sandbox policy refuses the launch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandboxed: Option<bool>,
    /// Whether this build supports Scrapling compatibility mode.
    pub scrapling_compat_supported: bool,
    /// The configured interactive engine (`chromium`, `lightpanda`, or
    /// `obscura`). Scrapling's browser tiers use Chromium either way.
    pub engine: String,
    /// The places looked, in order.
    pub searched: Vec<String>,
    pub install: InstallSupport,
    /// This worker's latest install job, running or finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<InstallProgress>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ChromiumInstallInput {
    /// Download even when a Chromium is already found (a system one, or
    /// the same version already downloaded).
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InstallStatus {
    /// A new background job started; follow `job_id`.
    Started,
    /// A job was already running; `job_id` is that job.
    Running,
    /// Nothing to do: a Chromium is already found (`path`, `version`).
    AlreadyInstalled,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ChromiumInstallOutput {
    /// The install job; its progress arrives as calls of
    /// `browser::on-chromium-install-progress` and in
    /// `browser::chromium::status` (`job`). Absent for `already-installed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    pub status: InstallStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// What `install.supported` says for this machine.
pub fn install_support() -> InstallSupport {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let platform = chromium::cft_platform(os, arch);
    InstallSupport {
        supported: platform.is_some(),
        platform: platform.map(str::to_string),
        dir: chromium::install_dir().display().to_string(),
        approx_download_mb: chromium::APPROX_DOWNLOAD_MB,
        reason: platform
            .is_none()
            .then(|| chromium::unsupported_reason(os, arch)),
    }
}

/// The status report. Blocking (runs the binary with `--version`); call
/// from spawn_blocking.
pub fn status(cfg: &WorkerConfig, network_confinement: NetworkConfinement) -> ChromiumStatusOutput {
    let env = chromium::SearchEnv::current(cfg);
    // A refused engine's configured executable must not even be run for a version probe.
    let resolved = cfg
        .check_engine(cfg.engine)
        .ok()
        .and_then(|()| env.resolve());
    let version = resolved
        .as_ref()
        .and_then(|r| crate::functions::doctor::chromium_version(&r.path));
    let installed_sha256 =
        chromium::read_current(&chromium::install_dir()).and_then(|install| install.sha256);
    ChromiumStatusOutput {
        found: resolved.is_some(),
        path: resolved.as_ref().map(|r| r.path.display().to_string()),
        version,
        configured_version: cfg.chromium_version.clone(),
        configured_sha256: cfg.chromium_sha256.clone(),
        installed_sha256,
        network_confinement,
        source: resolved.as_ref().map(|r| r.source),
        scrapling_compat_supported: crate::config::scrapling_compat_supported(),
        sandboxed: resolved.as_ref().and_then(|r| {
            chromium::launch_status(
                chromium::needs_no_sandbox(r),
                cfg.allow_unsandboxed_chromium,
            )
        }),
        engine: cfg.engine.as_str().to_string(),
        searched: env.searched(),
        install: install_support(),
        job: chromium::install::latest_job(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_status_is_kebab_case() {
        let out = ChromiumInstallOutput {
            job_id: None,
            status: InstallStatus::AlreadyInstalled,
            path: Some("/usr/bin/chromium".to_string()),
            version: None,
        };
        let v = serde_json::to_value(out).unwrap();
        assert_eq!(v["status"], "already-installed");
        assert!(v.get("job_id").is_none());
    }

    #[test]
    fn install_support_matches_the_platform_table() {
        let support = install_support();
        assert_eq!(
            support.supported,
            chromium::host_platform().is_some(),
            "{support:?}"
        );
        assert_eq!(support.supported, support.reason.is_none());
        assert!(support.dir.ends_with("chrome"), "{}", support.dir);
        assert_eq!(support.approx_download_mb, chromium::APPROX_DOWNLOAD_MB);
    }

    #[test]
    fn install_input_defaults_to_no_force() {
        let input: ChromiumInstallInput = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(!input.force);
        let schema = serde_json::to_value(schemars::schema_for!(ChromiumInstallInput)).unwrap();
        let properties = schema["properties"].as_object().unwrap();
        assert_eq!(properties.len(), 1);
        assert!(properties.contains_key("force"));
    }

    #[test]
    fn status_reports_the_configured_pin() {
        let config = WorkerConfig {
            chromium_version: Some("141.0.7390.54".to_string()),
            ..WorkerConfig::default()
        };
        let status = status(&config, NetworkConfinement::not_running());
        assert_eq!(status.configured_version.as_deref(), Some("141.0.7390.54"));
    }
}
