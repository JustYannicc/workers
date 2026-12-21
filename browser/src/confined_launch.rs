//! One confined Chromium launch, shared by the interactive browser and local Scrapling: the
//! gate, the forward channel, the filter port's forward and the release, in that order.
//!
//! A launch is prepared, the caller spawns the wrapper (`ProcessWrapper`) however its CDP client
//! needs, records the wrapper's pid, then `admit`s it. Chromium execs only after the worker has
//! read the namespace's observation from a process of this launch, found it loopback-only, and
//! had the filter port forwarded in. Anything else leaves no Chromium.

use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::chromium_launcher::ProcessWrapper;
use crate::network_confinement::{
    ExecGate, GateOutcome, LaunchRefusal, NetworkConfinement, masked_folder_issue,
};
use crate::network_forwarder::NetworkForwarder;

/// A launch ready for its wrapper to be spawned.
pub(crate) struct Prepared {
    gate: ExecGate,
    forwarder: NetworkForwarder,
    namespace_socket: OwnedFd,
    worker_namespace_inode: u64,
    launcher_pid: Arc<OnceLock<u32>>,
    wrapper: ProcessWrapper,
}

/// A launch whose Chromium may now exec. Keep `gate` and `namespace_socket` until Chromium has
/// answered its first CDP command, then drop them.
pub(crate) struct Admitted {
    pub forwarder: NetworkForwarder,
    pub confinement: NetworkConfinement,
    pub namespace_socket: OwnedFd,
    pub gate: ExecGate,
}

/// Prepare a launch. `data_dir` holds the gate's receipt and must be visible inside the
/// namespace, as must `profile` (Chromium's user data directory).
pub(crate) fn prepare(
    data_dir: &Path,
    receipt_name: &str,
    profile: &Path,
    pending: &mut Option<String>,
) -> Result<Prepared, String> {
    prepare_with_home(
        data_dir,
        receipt_name,
        profile,
        std::env::var_os("HOME"),
        pending,
    )
}

/// [`prepare`] with `HOME`'s value given, where the gate goes.
fn prepare_with_home(
    data_dir: &Path,
    receipt_name: &str,
    profile: &Path,
    home: Option<std::ffi::OsString>,
    pending: &mut Option<String>,
) -> Result<Prepared, String> {
    use std::os::fd::AsRawFd;

    *pending = Some("the Chromium data directory is hidden inside the namespace".to_string());
    for (label, path) in [
        ("the browser data directory", data_dir),
        ("Chromium's profile directory", profile),
    ] {
        if let Some(issue) = masked_folder_issue(label, path) {
            *pending = Some(issue.clone());
            return Err(issue);
        }
    }
    *pending = Some("the worker network namespace could not be identified".to_string());
    let worker_namespace_inode = crate::network_confinement::worker_namespace_inode()
        .map_err(|error| format!("cannot read the worker's network namespace: {error}"))?;
    // The gate's errors carry no host path, so the reason itself goes to diagnostics.
    let gate = ExecGate::bind_with_home(data_dir, receipt_name, home).map_err(|error| {
        *pending = Some(format!(
            "the Chromium namespace gate could not be created: {error}"
        ));
        format!("cannot create the Chromium namespace gate: {error}")
    })?;
    *pending = Some("the filter forward channel could not be prepared".to_string());
    let (forwarder, namespace_socket) = NetworkForwarder::start_pair()
        .map_err(|error| format!("cannot create the Chromium forward channel: {error}"))?;
    *pending = Some("the Chromium namespace launcher could not be started".to_string());
    let wrapper =
        crate::chromium_launcher::process_wrapper(gate.path(), namespace_socket.as_raw_fd())?;
    Ok(Prepared {
        gate,
        forwarder,
        namespace_socket,
        worker_namespace_inode,
        launcher_pid: Arc::new(OnceLock::new()),
        wrapper,
    })
}

impl Prepared {
    pub(crate) fn wrapper(&self) -> &ProcessWrapper {
        &self.wrapper
    }

    /// Set to the wrapper's pid as soon as it is spawned. The gate reads reports only from that
    /// process and its descendants.
    pub(crate) fn launcher_pid(&self) -> Arc<OnceLock<u32>> {
        self.launcher_pid.clone()
    }

    /// Verify the namespace, forward the filter's port, and let Chromium exec. `early_exit`
    /// resolves, with a message, when the wrapper ends or the launch otherwise fails first.
    pub(crate) async fn admit(
        self,
        early_exit: impl Future<Output = String>,
        proxy_port: u16,
        pending: &mut Option<String>,
    ) -> Result<Admitted, String> {
        tokio::pin!(early_exit);
        *pending = Some("the Chromium network namespace could not be verified".to_string());
        let launcher = self.launcher_pid.clone();
        let root = move || launcher.get().copied();
        let outcome = tokio::select! {
            message = &mut early_exit => {
                // The wrapper reports a failed namespace on the gate just before it exits, so
                // its exit can be seen first: read that report briefly before giving up on it.
                let report = tokio::time::timeout(
                    std::time::Duration::from_secs(2),
                    self.gate.receive_report(self.worker_namespace_inode, &root),
                )
                .await;
                if let Ok(Ok(GateOutcome::Refused(refusal))) = report {
                    *pending = Some(refusal.to_string());
                    return Err(format!("Chromium was not started: {refusal}"));
                }
                return Err(message);
            }
            result = self.gate.receive_report(self.worker_namespace_inode, &root) => {
                result.map_err(|error| format!("Chromium namespace report could not be read: {error}"))?
            }
        };
        let report = match outcome {
            GateOutcome::Refused(refusal) => {
                *pending = Some(refusal.to_string());
                return Err(format!("Chromium was not started: {refusal}"));
            }
            GateOutcome::Report(report) => report,
        };
        if !report.status.active {
            let refusal = LaunchRefusal::NotLoopbackOnly(
                report
                    .status
                    .reason
                    .clone()
                    .unwrap_or_else(|| "the observation was incomplete".to_string()),
            );
            *pending = Some(refusal.to_string());
            return Err(format!("Chromium namespace was refused: {refusal}"));
        }

        *pending = Some("the Chromium filter forward was not acknowledged".to_string());
        tokio::select! {
            message = &mut early_exit => return Err(message),
            result = self.forwarder.add(proxy_port) => {
                result.map_err(|error| format!("registering Chromium's filter forward failed: {error}"))?;
            }
        }
        let confinement = report.status.clone();
        *pending = Some("the verified Chromium namespace gate could not be released".to_string());
        report.release().await.map_err(|error| {
            format!("releasing the verified Chromium namespace failed: {error}")
        })?;
        *pending = None;
        Ok(Admitted {
            forwarder: self.forwarder,
            confinement,
            namespace_socket: self.namespace_socket,
            gate: self.gate,
        })
    }
}

/// The filter's port from its proxy URL, which must be plain HTTP on 127.0.0.1.
pub(crate) fn local_filter_port(proxy_url: &str) -> Result<u16, String> {
    let parsed = url::Url::parse(proxy_url)
        .map_err(|error| format!("the browser filter returned an invalid proxy URL: {error}"))?;
    if parsed.scheme() != "http"
        || parsed.host_str() != Some("127.0.0.1")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(
            "the browser filter proxy must be an unauthenticated HTTP loopback URL".to_string(),
        );
    }
    parsed.port().ok_or_else(|| {
        "the browser filter proxy URL did not include its listening port".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data directory under the real HOME, which the namespace never masks (the system
    /// temporary folder is masked, so `prepare` would refuse it before reaching the gate).
    fn data_dir() -> std::path::PathBuf {
        let home = std::path::PathBuf::from(std::env::var_os("HOME").expect("HOME"));
        let data = home.join(format!(
            ".iii-prepare-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir(&data).unwrap();
        data
    }

    fn refusal(home: Option<std::ffi::OsString>, data: &Path) -> String {
        let mut pending = None;
        let result = prepare_with_home(
            data,
            "gate-dir.t",
            &data.join("profile"),
            home,
            &mut pending,
        );
        assert!(result.is_err(), "the gate was created");
        let reason = pending.expect("a pending reason");
        assert!(
            reason.starts_with("the Chromium namespace gate could not be created: "),
            "{reason}"
        );
        let home = std::env::var("HOME").unwrap();
        assert!(!reason.contains(&home), "{reason} names a host path");
        reason
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn gate_creation_failures_reach_diagnostics_with_their_reason_and_no_path() {
        use std::os::unix::fs::DirBuilderExt;
        let data = data_dir();

        assert!(refusal(None, &data).ends_with("HOME is unset"));

        let masked = std::path::PathBuf::from("/tmp").join(format!(
            "iii-prepare-home-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&masked)
            .unwrap();
        let reason = refusal(Some(masked.clone().into()), &data);
        assert!(reason.contains("HOME is under /tmp"), "{reason}");
        std::fs::remove_dir(&masked).unwrap();

        let long = data.join("h".repeat(120));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&long)
            .unwrap();
        let reason = refusal(Some(long.clone().into()), &data);
        assert!(
            reason.contains("Unix socket path limit is 108 bytes"),
            "{reason}"
        );
        assert!(!reason.contains(&"h".repeat(120)), "{reason}");
        std::fs::remove_dir(&long).unwrap();

        std::fs::write(data.join("gate-dir.t"), "/elsewhere/.iii-gate.abcdef\n").unwrap();
        let reason = refusal(std::env::var_os("HOME"), &data);
        assert!(reason.contains("recorded by an earlier launch"), "{reason}");
        assert!(!reason.contains("elsewhere"), "{reason}");
        std::fs::remove_file(data.join("gate-dir.t")).unwrap();

        std::fs::remove_dir_all(&data).unwrap();
    }
}
