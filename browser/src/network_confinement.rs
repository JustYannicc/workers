//! Evidence that the running Chromium was launched in a loopback-only network namespace.
//!
//! The in-namespace launcher reads link state and routes before it execs Chromium. `exec` keeps
//! the same PID and network namespace, and netns-run removes the child's capabilities before
//! starting it. The worker keeps that observation with the process it launched; it never treats
//! a config value as proof.

mod isolation;
pub(crate) use isolation::IsolationRefusal;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
#[cfg(any(target_os = "linux", test))]
use std::io;
use std::path::Path;

#[cfg(target_os = "linux")]
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InterfaceState {
    pub name: String,
    pub up: bool,
    pub has_address: bool,
}

/// A safe, address-free summary for `browser::doctor` and
/// `browser::chromium::status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NetworkConfinement {
    pub active: bool,
    pub interfaces: Vec<InterfaceState>,
    /// Interface names that have at least one route; route prefixes are omitted.
    pub routes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Explain a known reason the Linux namespace launcher cannot start safely.
/// This checks prerequisites without attempting to create a namespace.
/// `apparmor_restricts` is true when `kernel.apparmor_restrict_unprivileged_userns` is on and
/// this process runs unconfined, so a user namespace it makes holds no capability.
pub(crate) fn launcher_prerequisite_issue_for(
    os: &str,
    effective_uid: u32,
    capabilities: Option<(u64, u64)>,
    max_user_namespaces: Option<u64>,
    unprivileged_userns_clone: Result<Option<bool>, String>,
    apparmor_restricts: Result<bool, String>,
) -> Option<String> {
    if os != "linux" {
        return Some("loopback-only Chromium confinement requires Linux".to_string());
    }
    if effective_uid == 0 {
        return Some(
            "netns-run refuses a root caller; run the worker as an unprivileged user".to_string(),
        );
    }
    let Some((effective, permitted)) = capabilities else {
        return Some(
            "the worker's effective and permitted capabilities could not be read".to_string(),
        );
    };
    if effective != 0 || permitted != 0 {
        return Some(
            "netns-run refuses a caller with effective or permitted capabilities".to_string(),
        );
    }
    if max_user_namespaces.is_none() {
        return Some("the kernel's user-namespace limit could not be read".to_string());
    }
    if max_user_namespaces == Some(0) {
        return Some("the kernel disables user namespaces".to_string());
    }
    match unprivileged_userns_clone {
        Ok(Some(false)) => {
            return Some("the kernel disables unprivileged user namespaces".to_string());
        }
        Err(reason) => return Some(reason),
        _ => {}
    }
    match apparmor_restricts {
        Ok(true) => Some(
            "AppArmor restricts unprivileged user namespaces (kernel.apparmor_restrict_unprivileged_userns=1) and the worker runs unconfined"
                .to_string(),
        ),
        Ok(false) => None,
        Err(reason) => Some(reason),
    }
}

/// Whether AppArmor's unprivileged-userns restriction applies to a process with this label.
/// `restrict` is the sysctl's text (absent on kernels without it); `label` is the process's
/// AppArmor label. A process under a profile of its own may be allowed user namespaces by that
/// profile, which this cannot see, so only an unconfined process is reported.
pub(crate) fn apparmor_restricts_for(
    restrict: Option<&str>,
    label: Option<&str>,
) -> Result<bool, String> {
    match restrict.map(str::trim) {
        None | Some("0") => Ok(false),
        Some("1") => Ok(label.is_none_or(|label| {
            let label = label.trim().trim_end_matches('\0');
            label.is_empty() || label == "unconfined" || label.starts_with("unconfined ")
        })),
        Some(_) => Err(
            "the kernel's AppArmor unprivileged-userns restriction could not be parsed".to_string(),
        ),
    }
}

/// The first of netns-run's built-in masks that covers `path` inside Chromium's namespace.
/// Those folders are empty and private there, so anything the worker keeps under one is out of
/// Chromium's sight, and anything Chromium writes there is lost.
pub(crate) fn masked_in_namespace(path: &Path) -> Option<&'static str> {
    let resolved = resolve_existing_prefix(path);
    netns_run::BUILT_IN_MASKS.iter().copied().find(|mask| {
        let mask = Path::new(mask);
        let real = std::fs::canonicalize(mask).unwrap_or_else(|_| mask.to_path_buf());
        resolved.starts_with(&real) || resolved.starts_with(mask) || path.starts_with(mask)
    })
}

/// The real path of the longest existing ancestor of `path`, with the rest appended.
fn resolve_existing_prefix(path: &Path) -> std::path::PathBuf {
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = existing.canonicalize() {
            let mut resolved = real;
            for component in rest.iter().rev() {
                resolved.push(component);
            }
            return resolved;
        }
        match (
            existing.file_name().map(ToOwned::to_owned),
            existing.parent(),
        ) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                existing = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// A refusal for a folder that must be the same inside and outside Chromium's namespace.
pub(crate) fn masked_folder_issue(label: &str, path: &Path) -> Option<String> {
    masked_in_namespace(path).map(|mask| {
        format!(
            "{label} is under {mask}, which Chromium's network namespace replaces with an empty private folder; move it elsewhere"
        )
    })
}

/// Why a confined launch did not start, kept for `browser::doctor` and
/// `browser::chromium::status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LaunchRefusal {
    /// netns-run could not make the namespace: the step that failed and a fixed description.
    CreationRefused {
        step: &'static str,
        detail: &'static str,
    },
    /// A namespace was made, but it is not loopback-only (by netns-run's check or the worker's).
    NotLoopbackOnly(String),
}

impl std::fmt::Display for LaunchRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CreationRefused { step, detail } if detail.is_empty() => {
                write!(f, "namespace creation refused: {step}")
            }
            Self::CreationRefused { step, detail } => {
                write!(f, "namespace creation refused: {step} ({detail})")
            }
            Self::NotLoopbackOnly(reason) => write!(f, "namespace not loopback-only: {reason}"),
        }
    }
}

/// The steps the namespace launcher names before its first `": "`: netns-run's own, and the
/// wrapper's. Each is fixed text, so a match can be shown as it is.
const KNOWN_LAUNCHER_STEPS: &[&str] = &[
    "no socket filter",
    "no working folder",
    "no channel into the namespace",
    "no standard error for the namespace",
    "no runtime",
    "no pipe for the controls",
    "no signal handling",
    "the namespaces could not be made (new user, network, mount, IPC, UTS and pid namespaces with the caller's uid as their root)",
    "the namespace could not be made",
    "the child could not be started",
    "lost the namespace's first child",
    "invalid namespace launch request",
    "the launcher could not watch the worker",
];

/// Sort what the namespace launcher reported into the kinds diagnostics tell apart. Only a known
/// step name and a fixed description per error kind are kept: the rest of the launcher's text may
/// hold host paths, which diagnostics never carry. netns-run's own refusal of a namespace that is
/// not loopback-only says "was refused".
pub(crate) fn classify_launcher_failure(kind: &str, message: &str) -> LaunchRefusal {
    if kind == "permission_denied" {
        return LaunchRefusal::CreationRefused {
            step: "netns-run refused its caller",
            detail: "it runs as root or holds a capability",
        };
    }
    let first = message.split_once(": ").map_or(message, |(step, _)| step);
    let step = KNOWN_LAUNCHER_STEPS
        .iter()
        .copied()
        .find(|known| *known == first);
    if step == Some("the namespace could not be made")
        && message.contains("was refused: ")
        && message.contains("it and the namespace were stopped")
    {
        return LaunchRefusal::NotLoopbackOnly(
            "netns-run refused the namespace it made".to_string(),
        );
    }
    let detail = match kind {
        "invalid_input" => "the launch request could not be followed",
        "unsupported" => "this host cannot make the namespace",
        _ => "",
    };
    LaunchRefusal::CreationRefused {
        step: step.unwrap_or("an unrecognised launcher step"),
        detail,
    }
}

/// Why the last local Scrapling Chromium launch failed, when it did, for `browser::doctor` and
/// `browser::chromium::status`. Kept apart from the shared browser's, whose launches it never
/// replaces; a later successful Scrapling launch clears it.
static LAST_SCRAPLING_FAILURE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn record_scrapling_failure(reason: Option<String>) {
    *LAST_SCRAPLING_FAILURE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = reason;
}

pub(crate) fn last_scrapling_failure() -> Option<String> {
    LAST_SCRAPLING_FAILURE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

#[cfg(target_os = "linux")]
pub(crate) fn chromium_launch_prerequisite_issue() -> Option<String> {
    // SAFETY: geteuid(2) cannot fail.
    let effective_uid = unsafe { libc::geteuid() };
    let status = std::fs::read_to_string("/proc/self/status").ok();
    let capabilities = status.as_deref().and_then(|status| {
        Some((
            capability_from_status(status, "CapEff")?,
            capability_from_status(status, "CapPrm")?,
        ))
    });
    let max_user_namespaces = std::fs::read_to_string("/proc/sys/user/max_user_namespaces")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok());
    let unprivileged_userns_clone =
        match std::fs::read_to_string("/proc/sys/kernel/unprivileged_userns_clone") {
            Ok(value) => match value.trim() {
                "0" => Ok(Some(false)),
                "1" => Ok(Some(true)),
                _ => Err("the kernel's unprivileged-userns switch could not be parsed".to_string()),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!(
                "the kernel's unprivileged-userns switch could not be read: {error}"
            )),
        };
    let apparmor_restricts =
        match std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns") {
            Ok(restrict) => {
                let label = std::fs::read_to_string("/proc/self/attr/apparmor/current")
                    .or_else(|_| std::fs::read_to_string("/proc/self/attr/current"))
                    .ok();
                apparmor_restricts_for(Some(&restrict), label.as_deref())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                apparmor_restricts_for(None, None)
            }
            Err(error) => Err(format!(
                "the kernel's AppArmor unprivileged-userns restriction could not be read: {error}"
            )),
        };
    launcher_prerequisite_issue_for(
        "linux",
        effective_uid,
        capabilities,
        max_user_namespaces,
        unprivileged_userns_clone,
        apparmor_restricts,
    )
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn chromium_launch_prerequisite_issue() -> Option<String> {
    launcher_prerequisite_issue_for(
        std::env::consts::OS,
        1,
        Some((0, 0)),
        None,
        Ok(None),
        Ok(false),
    )
}

/// Collected inside the namespace, immediately before the process becomes Chromium.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observation {
    pub namespace_inode: u64,
    pub effective_uid: u32,
    pub effective_capabilities: u64,
    pub permitted_capabilities: u64,
    pub interfaces: Vec<InterfaceState>,
    pub routes: Vec<String>,
}

impl NetworkConfinement {
    pub fn not_running() -> Self {
        Self {
            active: false,
            interfaces: Vec::new(),
            routes: Vec::new(),
            reason: Some("not running".to_string()),
        }
    }

    pub(crate) fn unreadable(reason: impl Into<String>) -> Self {
        Self {
            active: false,
            interfaces: Vec::new(),
            routes: Vec::new(),
            reason: Some(reason.into()),
        }
    }

    /// Decide from launcher observations, never from settings. The worker namespace inode is
    /// read again when the browser is launched and compared to the child's observed inode.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn from_observation(observation: Observation, worker_namespace_inode: u64) -> Self {
        let mut result = Self {
            active: false,
            interfaces: observation.interfaces,
            routes: observation.routes,
            reason: None,
        };
        let mut names = std::collections::BTreeSet::new();
        if let Some(duplicate) = result
            .interfaces
            .iter()
            .find(|link| !names.insert(link.name.as_str()))
        {
            result.reason = Some(format!(
                "interface {} was reported more than once",
                duplicate.name
            ));
            return result;
        }
        let Some(loopback) = result.interfaces.iter().find(|link| link.name == "lo") else {
            result.reason = Some("loopback interface was not reported".to_string());
            return result;
        };
        if observation.namespace_inode == worker_namespace_inode {
            result.reason = Some("Chromium shares the worker's network namespace".to_string());
        } else if !loopback.up {
            result.reason = Some("loopback interface is down".to_string());
        } else if let Some(link) = result
            .interfaces
            .iter()
            .find(|link| link.name != "lo" && (link.up || link.has_address))
        {
            result.reason = Some(format!(
                "interface {} is {} and has_address={}",
                link.name,
                if link.up { "up" } else { "down" },
                link.has_address
            ));
        } else if let Some(route) = result.routes.iter().find(|route| route.as_str() != "lo") {
            result.reason = Some(format!("route uses interface {route}"));
        } else if observation.effective_uid == 0
            || observation.effective_capabilities != 0
            || observation.permitted_capabilities != 0
        {
            result.reason = Some("Chromium launcher child is privileged".to_string());
        } else {
            result.active = true;
        }
        result
    }
}

/// The launcher-side observation. This runs inside the namespace, so getifaddrs and `/proc/self`
/// refer to the same network namespace Chromium will inherit across `exec`.
#[cfg(target_os = "linux")]
pub(crate) fn observe_current() -> io::Result<Observation> {
    Ok(Observation {
        namespace_inode: worker_namespace_inode()?,
        effective_uid: unsafe { libc::geteuid() },
        effective_capabilities: capability("CapEff")?,
        permitted_capabilities: capability("CapPrm")?,
        interfaces: current_interfaces()?,
        routes: route_interfaces(Path::new("/proc/self/net"))?,
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn worker_namespace_inode() -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;

    std::fs::metadata("/proc/self/ns/net").map(|namespace| namespace.ino())
}

/// What the launcher sends over the gate: the namespace it is about to exec Chromium in, or, from
/// the wrapper outside, why netns-run could not make one.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum GateMessage {
    Observation(Observation),
    LaunchFailed { kind: String, message: String },
}

/// Gate directories this process holds open right now. Diagnostics never probe one of these: a
/// launch may be waiting for its report on it.
#[cfg(target_os = "linux")]
static LIVE_GATES: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

#[cfg(target_os = "linux")]
fn live_gates() -> std::sync::MutexGuard<'static, Vec<std::path::PathBuf>> {
    LIVE_GATES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The receipt the shared browser's gate is recorded under, in the worker's data directory.
#[cfg(target_os = "linux")]
pub(crate) const SHARED_RECEIPT: &str = "gate-dir";

/// A private, one-shot gate between the worker and the launcher wrapper inside the namespace.
/// The wrapper reports its namespace before exec and cannot start Chromium until `release`.
#[cfg(target_os = "linux")]
pub(crate) struct ExecGate {
    directory: std::path::PathBuf,
    path: std::path::PathBuf,
    receipt: std::path::PathBuf,
    listener: tokio::net::UnixListener,
}

#[cfg(target_os = "linux")]
pub(crate) struct GateReport {
    pub status: NetworkConfinement,
    stream: tokio::net::UnixStream,
}

/// What a launch's gate learned first from a process of that launch.
#[cfg(target_os = "linux")]
pub(crate) enum GateOutcome {
    Report(GateReport),
    Refused(LaunchRefusal),
}

#[cfg(target_os = "linux")]
impl ExecGate {
    /// `receipt_name` is the file under `data_dir` that names this gate's directory, so one a
    /// killed worker left behind can be found and removed: [`SHARED_RECEIPT`] for the shared
    /// browser, `gate-dir.<id>` for each local Scrapling launch.
    ///
    /// Every error it returns is free of host paths, so its text can go to diagnostics as it is.
    pub(crate) fn bind(data_dir: &Path, receipt_name: &str) -> io::Result<Self> {
        Self::bind_with_home(data_dir, receipt_name, std::env::var_os("HOME"))
    }

    /// [`ExecGate::bind`] with `HOME`'s value given.
    pub(crate) fn bind_with_home(
        data_dir: &Path,
        receipt_name: &str,
        home: Option<std::ffi::OsString>,
    ) -> io::Result<Self> {
        let receipt = data_dir.join(receipt_name);
        if let Some(path) = remove_recorded_gate_at(&receipt)? {
            tracing::warn!(
                path,
                "a Chromium gate directory recorded by an earlier launch was left in place"
            );
            return Err(io::Error::other(
                "a gate directory recorded by an earlier launch is still in place: it failed a safety check or a process still listens on it",
            ));
        }
        let home = checked_home_value(home)?;
        if let Some(mask) = masked_in_namespace(&home) {
            return Err(io::Error::other(format!(
                "HOME is under {mask}, which Chromium's network namespace replaces with an empty private folder, so the launcher inside could not reach its gate"
            )));
        }
        let directory = create_gate_directory(&home)?;
        let path = directory.join("s");
        if let Err(error) = write_gate_receipt(&receipt, &directory) {
            let _ = std::fs::remove_dir_all(&directory);
            return Err(error);
        }
        let length = gate_socket_path_length(&path);
        if length >= 108 {
            let _ = std::fs::remove_file(&receipt);
            let _ = std::fs::remove_dir_all(&directory);
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Chromium namespace gate socket path is {length} bytes; Unix socket path limit is 108 bytes"
                ),
            ));
        }
        let listener = match tokio::net::UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) => {
                let _ = std::fs::remove_file(&receipt);
                let _ = std::fs::remove_dir_all(&directory);
                return Err(error);
            }
        };
        use std::os::unix::fs::PermissionsExt;
        if let Err(error) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        {
            drop(listener);
            let _ = std::fs::remove_file(&receipt);
            let _ = std::fs::remove_dir_all(&directory);
            return Err(error);
        }
        live_gates().push(directory.clone());
        Ok(Self {
            directory,
            path,
            receipt,
            listener,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Wait for the first report from a process of this launch. A connection is read only when
    /// the kernel says its peer runs as this uid and descends from the wrapper this launch
    /// spawned (`launcher` returns that pid once it is spawned); any other connection, such as a
    /// stray probe, is closed unread and the gate keeps waiting.
    pub(crate) async fn receive_report(
        &self,
        worker_namespace_inode: u64,
        launcher: &(dyn Fn() -> Option<u32> + Sync),
    ) -> io::Result<GateOutcome> {
        loop {
            let (stream, _) = self.listener.accept().await?;
            if !admitted_peer(&stream, launcher) {
                tracing::warn!(
                    "a process outside this Chromium launch connected to its namespace gate; ignored"
                );
                continue;
            }
            let (message, stream) = tokio::time::timeout(
                std::time::Duration::from_secs(10),
                read_gate_message(stream),
            )
            .await
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "namespace launcher connected but sent no report",
                )
            })??;
            return Ok(match message {
                GateMessage::Observation(observation) => GateOutcome::Report(GateReport {
                    status: NetworkConfinement::from_observation(
                        observation,
                        worker_namespace_inode,
                    ),
                    stream,
                }),
                GateMessage::LaunchFailed { kind, message } => {
                    GateOutcome::Refused(classify_launcher_failure(&kind, &message))
                }
            });
        }
    }
}

#[cfg(target_os = "linux")]
async fn read_gate_message(
    mut stream: tokio::net::UnixStream,
) -> io::Result<(GateMessage, tokio::net::UnixStream)> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > 64 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "namespace launcher report has an invalid length",
        ));
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await?;
    let message = serde_json::from_slice(&bytes).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("namespace launcher report is invalid: {error}"),
        )
    })?;
    Ok((message, stream))
}

/// Whether the kernel's credentials for a gate connection name a process of this launch.
#[cfg(target_os = "linux")]
fn admitted_peer(
    stream: &tokio::net::UnixStream,
    launcher: &(dyn Fn() -> Option<u32> + Sync),
) -> bool {
    let Some(root) = launcher() else {
        return false;
    };
    let Ok(credentials) = stream.peer_cred() else {
        return false;
    };
    // SAFETY: geteuid(2) cannot fail.
    if credentials.uid() != unsafe { libc::geteuid() } {
        return false;
    }
    let Some(pid) = credentials.pid().and_then(|pid| u32::try_from(pid).ok()) else {
        return false;
    };
    descends_from(pid, root, proc_parent)
}

/// Walk parents from `pid` until `root` (true) or the top (false). The kernel gives a peer's pid
/// in this process's pid namespace, where every process of the launch is visible.
#[cfg(any(target_os = "linux", test))]
fn descends_from(pid: u32, root: u32, parent_of: impl Fn(u32) -> Option<u32>) -> bool {
    let mut current = pid;
    for _ in 0..64 {
        if current == root {
            return true;
        }
        if current <= 1 {
            return false;
        }
        match parent_of(current) {
            Some(parent) if parent != current => current = parent,
            _ => return false,
        }
    }
    false
}

/// The parent pid from `/proc/<pid>/stat`; the command name may hold spaces and parentheses, so
/// the fields are read after its last `)`.
#[cfg(any(target_os = "linux", test))]
fn parent_from_stat(stat: &str) -> Option<u32> {
    let after = &stat[stat.rfind(')')? + 1..];
    let mut fields = after.split_ascii_whitespace();
    let _state = fields.next()?;
    fields.next()?.parse().ok()
}

#[cfg(target_os = "linux")]
fn proc_parent(pid: u32) -> Option<u32> {
    parent_from_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

#[cfg(target_os = "linux")]
impl GateReport {
    pub(crate) async fn release(mut self) -> io::Result<()> {
        self.stream.write_all(&[1]).await
    }
}

#[cfg(target_os = "linux")]
impl Drop for ExecGate {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
        let _ = std::fs::remove_file(&self.receipt);
        live_gates().retain(|directory| directory != &self.directory);
    }
}

#[cfg(target_os = "linux")]
fn checked_home() -> io::Result<std::path::PathBuf> {
    checked_home_value(std::env::var_os("HOME"))
}

#[cfg(target_os = "linux")]
fn checked_home_value(home: Option<std::ffi::OsString>) -> io::Result<std::path::PathBuf> {
    let home = home.ok_or_else(|| io::Error::other("HOME is unset"))?;
    checked_home_path(Path::new(&home), unsafe { libc::geteuid() })
}

#[cfg(target_os = "linux")]
fn checked_home_path(path: &Path, uid: u32) -> io::Result<std::path::PathBuf> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let metadata = std::fs::metadata(path)
        .map_err(|error| io::Error::other(format!("HOME is invalid: {error}")))?;
    if !metadata.is_dir() {
        return Err(io::Error::other("HOME is not a directory"));
    }
    if metadata.uid() != uid {
        return Err(io::Error::other("HOME is not owned by this uid"));
    }
    if metadata.permissions().mode() & 0o022 != 0 {
        return Err(io::Error::other("HOME is group- or other-writable"));
    }
    path.canonicalize()
}

#[cfg(target_os = "linux")]
fn gate_socket_path_length(path: &Path) -> usize {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().len()
}

#[cfg(target_os = "linux")]
fn create_gate_directory(home: &Path) -> io::Result<std::path::PathBuf> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let template = home.join(".iii-gate.XXXXXX");
    let template = CString::new(template.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let mut bytes = template.into_bytes_with_nul();
    // SAFETY: `bytes` is a writable NUL-terminated template and mkdtemp replaces XXXXXX.
    let created = unsafe { libc::mkdtemp(bytes.as_mut_ptr().cast()) };
    if created.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: mkdtemp returns the same valid NUL-terminated buffer.
    let path = unsafe { std::ffi::CStr::from_ptr(created) }
        .to_string_lossy()
        .into_owned();
    Ok(path.into())
}

#[cfg(target_os = "linux")]
fn write_gate_receipt(receipt: &Path, directory: &Path) -> io::Result<()> {
    use std::io::Write;
    let mut temporary = receipt.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = std::path::PathBuf::from(temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    writeln!(file, "{}", directory.display())?;
    file.sync_all()?;
    std::fs::rename(temporary, receipt)
}

/// Whether a file in the data directory is a gate receipt.
#[cfg(any(target_os = "linux", test))]
fn is_gate_receipt(name: &str) -> bool {
    name == "gate-dir" || (name.starts_with("gate-dir.") && !name.ends_with(".tmp"))
}

/// Remove the gate directories named in this worker's receipts whose launch is over. Returns the
/// paths retained because they failed a safety check or a process still listens on them.
#[cfg(target_os = "linux")]
pub(crate) fn remove_recorded_gates(data_dir: &Path) -> io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(data_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut retained = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_name().to_str().is_some_and(is_gate_receipt) {
            continue;
        }
        if let Some(path) = remove_recorded_gate_at(&entry.path())? {
            retained.push(path);
        }
    }
    Ok(retained)
}

/// Remove only the one gate directory named in `receipt`. It never connects to the socket: a
/// launch of this process may be waiting on it, so a gate this process holds is left alone and
/// any other is judged by whether the kernel lists a socket bound at its path.
#[cfg(target_os = "linux")]
fn remove_recorded_gate_at(receipt: &Path) -> io::Result<Option<String>> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    let text = match std::fs::read_to_string(receipt) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let path = Path::new(text.trim());
    if live_gates().iter().any(|live| live == path) {
        return Ok(None);
    }
    let home = match checked_home() {
        Ok(home) => home,
        Err(_) => return Ok(Some(text.trim().to_owned())),
    };
    if path.parent() != Some(home.as_path())
        || !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(".iii-gate."))
    {
        return Ok(Some(text.trim().to_owned()));
    }
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let _ = std::fs::remove_file(receipt);
            return Ok(None);
        }
        Err(_) => return Ok(Some(path.display().to_string())),
    };
    if !metadata.is_dir()
        || metadata.uid() != unsafe { libc::geteuid() }
        || metadata.permissions().mode() & 0o777 != 0o700
    {
        return Ok(Some(path.display().to_string()));
    }
    let mut entries = std::fs::read_dir(path)?;
    let Some(entry) = entries.next() else {
        return Ok(Some(path.display().to_string()));
    };
    let entry = entry?;
    if entries.next().is_some() || entry.file_name() != "s" || !entry.file_type()?.is_socket() {
        return Ok(Some(path.display().to_string()));
    }
    let bound = std::fs::read_to_string("/proc/net/unix")
        .map(|table| unix_socket_bound(&table, &entry.path()));
    if !matches!(bound, Ok(false)) {
        return Ok(Some(path.display().to_string()));
    }
    std::fs::remove_file(entry.path())?;
    std::fs::remove_dir(path)?;
    let _ = std::fs::remove_file(receipt);
    Ok(None)
}

/// Whether `/proc/net/unix` lists a socket bound at `path`; its last column is the bound path.
#[cfg(any(target_os = "linux", test))]
fn unix_socket_bound(table: &str, path: &Path) -> bool {
    let path = path.to_string_lossy();
    table
        .lines()
        .skip(1)
        .any(|row| row.split_ascii_whitespace().nth(7) == Some(path.as_ref()))
}

#[cfg(target_os = "linux")]
fn send_gate_message(
    gate_path: &Path,
    message: &GateMessage,
) -> io::Result<std::os::unix::net::UnixStream> {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let bytes = serde_json::to_vec(message)
        .map_err(|error| io::Error::other(format!("serializing launcher report: {error}")))?;
    let length = u32::try_from(bytes.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "launcher report is too large"))?;
    let mut stream = UnixStream::connect(gate_path)?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(5)))?;
    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(&bytes)?;
    Ok(stream)
}

/// Called by the internal exec wrapper after `netns-run` has made the namespace and before it
/// replaces itself with Chromium.
#[cfg(target_os = "linux")]
pub(crate) fn report_and_wait(gate_path: &Path) -> io::Result<()> {
    use std::io::Read;

    let observation = observe_current()?;
    let mut stream = send_gate_message(gate_path, &GateMessage::Observation(observation))?;
    let mut answer = [0; 1];
    stream.read_exact(&mut answer)?;
    if answer[0] == 1 {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "worker refused the network namespace observation; Chromium was not started",
        ))
    }
}

/// Called by the wrapper outside the namespace when netns-run could not start Chromium, so the
/// worker learns the failed step instead of only a closed pipe. Best effort: a worker that has
/// stopped waiting simply never reads it.
#[cfg(target_os = "linux")]
pub(crate) fn report_launch_failure(gate_path: &Path, error: &io::Error) {
    let kind = match error.kind() {
        io::ErrorKind::PermissionDenied => "permission_denied",
        io::ErrorKind::InvalidInput => "invalid_input",
        io::ErrorKind::Unsupported => "unsupported",
        _ => "setup",
    };
    let _ = send_gate_message(
        gate_path,
        &GateMessage::LaunchFailed {
            kind: kind.to_string(),
            message: error.to_string(),
        },
    );
}

#[cfg(target_os = "linux")]
fn capability(name: &str) -> io::Result<u64> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    capability_from_status(&status, name).ok_or_else(|| {
        io::Error::other(format!(
            "{name} is absent or malformed in /proc/self/status"
        ))
    })
}

#[cfg(target_os = "linux")]
fn capability_from_status(status: &str, name: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(&format!("{name}:")))
        .and_then(|value| u64::from_str_radix(value.trim(), 16).ok())
}

#[cfg(target_os = "linux")]
fn current_interfaces() -> io::Result<Vec<InterfaceState>> {
    use std::collections::btree_map::Entry;
    use std::ffi::CStr;

    struct IfAddrs(*mut libc::ifaddrs);
    impl Drop for IfAddrs {
        fn drop(&mut self) {
            // SAFETY: getifaddrs filled this list and the guard owns it until this point.
            unsafe { libc::freeifaddrs(self.0) };
        }
    }

    let mut head = std::ptr::null_mut();
    // SAFETY: getifaddrs writes one allocated linked list to `head` on success.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if head.is_null() {
        return Err(io::Error::other("getifaddrs returned no interfaces"));
    }
    let _guard = IfAddrs(head);
    let mut interfaces = BTreeMap::new();
    let mut current = head;
    while !current.is_null() {
        // SAFETY: `current` is a node in the list owned by `_guard`.
        let item = unsafe { &*current };
        if !item.ifa_name.is_null() {
            // SAFETY: getifaddrs gives each node a NUL-terminated interface name.
            let name = unsafe { CStr::from_ptr(item.ifa_name) }
                .to_string_lossy()
                .into_owned();
            let state = match interfaces.entry(name) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(InterfaceState {
                    name: String::new(),
                    up: false,
                    has_address: false,
                }),
            };
            state.up |= item.ifa_flags as u32 & libc::IFF_UP as u32 != 0;
            if !item.ifa_addr.is_null() {
                // SAFETY: a non-null ifa_addr points at a sockaddr supplied by getifaddrs.
                let family = unsafe { (*item.ifa_addr).sa_family as libc::c_int };
                state.has_address |= family == libc::AF_INET || family == libc::AF_INET6;
            }
        }
        current = item.ifa_next;
    }
    let mut output = interfaces.into_iter().collect::<Vec<_>>();
    for (name, state) in &mut output {
        state.name.clone_from(name);
    }
    let output = output
        .into_iter()
        .map(|(_, state)| state)
        .collect::<Vec<_>>();
    if output.is_empty() {
        return Err(io::Error::other("getifaddrs found no named interfaces"));
    }
    Ok(output)
}

/// Read only route-interface names. Prefixes and gateways stay inside the launcher and never
/// appear in doctor output.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn route_interfaces(proc_net: &Path) -> io::Result<Vec<String>> {
    let ipv4 = std::fs::read_to_string(proc_net.join("route"))?;
    let ipv6 = std::fs::read_to_string(proc_net.join("ipv6_route"))?;
    let mut interfaces = Vec::new();
    for (line_number, line) in ipv4.lines().enumerate() {
        if line_number == 0 || line.trim().is_empty() {
            continue;
        }
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let name = fields
            .first()
            .filter(|_| fields.len() >= 11)
            .ok_or_else(|| io::Error::other("IPv4 route entry is malformed"))?;
        interfaces.push((*name).to_string());
    }
    for line in ipv6.lines().filter(|line| !line.trim().is_empty()) {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let name = fields
            .last()
            .filter(|_| fields.len() == 10)
            .ok_or_else(|| io::Error::other("IPv6 route entry is malformed"))?;
        interfaces.push((*name).to_string());
    }
    interfaces.sort();
    interfaces.dedup();
    Ok(interfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrapling_failure_is_kept_until_a_later_launch_clears_it() {
        record_scrapling_failure(Some("namespace creation refused: no runtime".to_string()));
        assert_eq!(
            last_scrapling_failure().as_deref(),
            Some("namespace creation refused: no runtime")
        );
        record_scrapling_failure(None);
        assert_eq!(last_scrapling_failure(), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn recorded_dead_gate_is_removed_but_unrecorded_directory_is_untouched() {
        let home = checked_home().unwrap();
        let data = std::env::temp_dir().join(format!("browser-gate-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let stale = create_gate_directory(&home).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(stale.join("s")).unwrap();
        drop(listener);
        std::fs::write(data.join("gate-dir"), format!("{}\n", stale.display())).unwrap();
        assert!(remove_recorded_gates(&data).unwrap().is_empty());
        assert!(!stale.exists());

        let unrecorded = create_gate_directory(&home).unwrap();
        assert!(remove_recorded_gates(&data).unwrap().is_empty());
        assert!(unrecorded.is_dir());
        std::fs::remove_dir(unrecorded).unwrap();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn home_validation_and_gate_path_length_report_the_failure_reason() {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            checked_home_value(None).unwrap_err().to_string(),
            "HOME is unset"
        );
        let missing = checked_home_path(Path::new("/path/that/does/not/exist"), unsafe {
            libc::geteuid()
        })
        .unwrap_err();
        assert!(missing.to_string().contains("HOME is invalid"));
        let home = checked_home().unwrap();
        assert!(
            checked_home_path(&home, unsafe { libc::geteuid() } + 1)
                .unwrap_err()
                .to_string()
                .contains("not owned by this uid")
        );
        let temp = std::env::temp_dir().join(format!("home-check-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&temp).unwrap();
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o770)).unwrap();
        assert!(
            checked_home_path(&temp, unsafe { libc::geteuid() })
                .unwrap_err()
                .to_string()
                .contains("group- or other-writable")
        );
        std::fs::remove_dir(temp).unwrap();
        let too_long_value = format!("/{}", "x".repeat(108));
        let too_long = Path::new(&too_long_value);
        let length = gate_socket_path_length(too_long);
        let message = format!(
            "Chromium namespace gate socket path is {length} bytes; Unix socket path limit is 108 bytes"
        );
        assert!(message.contains("109 bytes"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn recorded_gate_with_extra_file_or_live_socket_is_reported_and_retained() {
        use std::os::unix::fs::PermissionsExt;
        let home = checked_home().unwrap();
        let data = std::env::temp_dir().join(format!("browser-gate-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let live = create_gate_directory(&home).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(live.join("s")).unwrap();
        std::fs::write(data.join("gate-dir"), format!("{}\n", live.display())).unwrap();
        assert_eq!(
            remove_recorded_gates(&data).unwrap(),
            vec![live.to_str().unwrap().to_owned()]
        );
        drop(listener);
        std::fs::remove_file(live.join("s")).unwrap();
        std::fs::remove_dir(live).unwrap();

        let extra = create_gate_directory(&home).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(extra.join("s")).unwrap();
        drop(listener);
        std::fs::write(extra.join("extra"), b"keep").unwrap();
        std::fs::write(data.join("gate-dir"), format!("{}\n", extra.display())).unwrap();
        assert_eq!(
            remove_recorded_gates(&data).unwrap(),
            vec![extra.to_str().unwrap().to_owned()]
        );
        drop(std::fs::remove_file(extra.join("s")));
        std::fs::remove_file(extra.join("extra")).unwrap();
        std::fs::remove_dir(extra).unwrap();

        let wrong_mode = create_gate_directory(&home).unwrap();
        std::os::unix::fs::symlink("missing", wrong_mode.join("s")).unwrap();
        std::fs::set_permissions(&wrong_mode, std::fs::Permissions::from_mode(0o750)).unwrap();
        std::fs::write(data.join("gate-dir"), format!("{}\n", wrong_mode.display())).unwrap();
        assert_eq!(
            remove_recorded_gates(&data).unwrap(),
            vec![wrong_mode.to_str().unwrap().to_owned()]
        );
        std::fs::remove_file(wrong_mode.join("s")).unwrap();
        std::fs::set_permissions(&wrong_mode, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir(wrong_mode).unwrap();
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn launcher_prerequisites_fail_closed_for_known_unsupported_hosts() {
        let no_caps = Some((0, 0));
        assert!(
            launcher_prerequisite_issue_for("macos", 501, no_caps, Some(1), Ok(None), Ok(false))
                .unwrap()
                .contains("requires Linux")
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 0, no_caps, Some(1), Ok(None), Ok(false))
                .unwrap()
                .contains("root")
        );
        assert!(
            launcher_prerequisite_issue_for(
                "linux",
                1000,
                Some((0, 1)),
                Some(1),
                Ok(None),
                Ok(false)
            )
            .unwrap()
            .contains("capabilities")
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, None, Some(1), Ok(None), Ok(false))
                .is_some()
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, no_caps, None, Ok(None), Ok(false))
                .is_some()
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, no_caps, Some(0), Ok(None), Ok(false))
                .unwrap()
                .contains("disables user namespaces")
        );
        assert!(
            launcher_prerequisite_issue_for(
                "linux",
                1000,
                no_caps,
                Some(1),
                Ok(Some(false)),
                Ok(false)
            )
            .unwrap()
            .contains("disables unprivileged user namespaces")
        );
        assert_eq!(
            launcher_prerequisite_issue_for(
                "linux",
                1000,
                no_caps,
                Some(1),
                Ok(Some(true)),
                Ok(false)
            ),
            None
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, no_caps, Some(1), Ok(None), Ok(true))
                .unwrap()
                .contains("apparmor_restrict_unprivileged_userns=1")
        );
        assert!(
            launcher_prerequisite_issue_for(
                "linux",
                1000,
                no_caps,
                Some(1),
                Ok(None),
                Err("unreadable".to_string())
            )
            .is_some()
        );
    }

    fn observation(interfaces: &[(&str, bool, bool)], routes: &[&str]) -> Observation {
        Observation {
            namespace_inode: 2,
            effective_uid: 1000,
            effective_capabilities: 0,
            permitted_capabilities: 0,
            interfaces: interfaces
                .iter()
                .map(|(name, up, has_address)| InterfaceState {
                    name: (*name).to_string(),
                    up: *up,
                    has_address: *has_address,
                })
                .collect(),
            routes: routes.iter().map(|route| (*route).to_string()).collect(),
        }
    }

    #[test]
    fn loopback_only_accepts_down_fallback_interfaces_without_addresses() {
        let result = NetworkConfinement::from_observation(
            observation(&[("lo", true, true), ("sit0", false, false)], &["lo"]),
            1,
        );
        assert!(result.active, "{result:?}");
        assert_eq!(result.interfaces[1].name, "sit0");
    }

    #[test]
    fn a_shared_namespace_is_never_reported_as_confined() {
        let result =
            NetworkConfinement::from_observation(observation(&[("lo", true, true)], &["lo"]), 2);
        assert!(!result.active);
        assert_eq!(
            result.reason.as_deref(),
            Some("Chromium shares the worker's network namespace")
        );
    }

    #[test]
    fn an_up_or_addressed_fallback_interface_fails_closed() {
        for (name, up, has_address) in [("tunl0", true, false), ("sit0", false, true)] {
            let result = NetworkConfinement::from_observation(
                observation(&[("lo", true, true), (name, up, has_address)], &["lo"]),
                1,
            );
            assert!(!result.active, "{result:?}");
            assert!(result.reason.as_deref().unwrap().contains(name));
        }
    }

    #[test]
    fn non_loopback_routes_and_privileged_children_fail_closed() {
        let routed = NetworkConfinement::from_observation(
            observation(&[("lo", true, true)], &["lo", "eth0"]),
            1,
        );
        assert!(!routed.active);
        assert_eq!(routed.reason.as_deref(), Some("route uses interface eth0"));

        let mut privileged = observation(&[("lo", true, true)], &["lo"]);
        privileged.effective_uid = 0;
        assert!(!NetworkConfinement::from_observation(privileged, 1).active);

        let mut permitted = observation(&[("lo", true, true)], &["lo"]);
        permitted.permitted_capabilities = 1 << 12;
        assert!(!NetworkConfinement::from_observation(permitted, 1).active);
    }

    #[test]
    fn loopback_must_be_present_and_up() {
        for interfaces in [
            vec![InterfaceState {
                name: "sit0".to_string(),
                up: false,
                has_address: false,
            }],
            vec![InterfaceState {
                name: "lo".to_string(),
                up: false,
                has_address: true,
            }],
        ] {
            let result = NetworkConfinement::from_observation(
                Observation {
                    namespace_inode: 2,
                    effective_uid: 1000,
                    effective_capabilities: 0,
                    permitted_capabilities: 0,
                    interfaces,
                    routes: Vec::new(),
                },
                1,
            );
            assert!(!result.active);
        }
    }

    #[test]
    fn duplicate_interface_names_are_rejected() {
        let result = NetworkConfinement::from_observation(
            observation(&[("lo", true, true), ("lo", false, false)], &["lo"]),
            1,
        );
        assert!(!result.active);
        assert_eq!(
            result.reason.as_deref(),
            Some("interface lo was reported more than once")
        );
    }

    #[test]
    fn route_reader_keeps_only_interface_names_and_refuses_malformed_rows() {
        let root =
            std::env::temp_dir().join(format!("browser-netns-route-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("route"),
            "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\nlo 0000007F 00000000 0001 0 0 0 000000FF 0 0 0\n",
        )
        .unwrap();
        std::fs::write(
            root.join("ipv6_route"),
            "00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000 00000000 00000000 00000000 01 lo\n",
        )
        .unwrap();
        assert_eq!(route_interfaces(&root).unwrap(), ["lo"]);

        std::fs::write(root.join("route"), "Iface Destination\nlo 0000007F\n").unwrap();
        assert!(route_interfaces(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn not_running_is_explicitly_inactive() {
        let result = NetworkConfinement::not_running();
        assert!(!result.active);
        assert!(result.interfaces.is_empty());
        assert_eq!(result.reason.as_deref(), Some("not running"));
    }

    #[test]
    fn apparmor_restriction_is_reported_only_for_an_unconfined_worker() {
        assert_eq!(apparmor_restricts_for(None, None), Ok(false));
        assert_eq!(
            apparmor_restricts_for(Some("0\n"), Some("unconfined\n")),
            Ok(false)
        );
        assert_eq!(
            apparmor_restricts_for(Some("1\n"), Some("unconfined\n")),
            Ok(true)
        );
        assert_eq!(apparmor_restricts_for(Some("1\n"), None), Ok(true));
        assert_eq!(
            apparmor_restricts_for(Some("1\n"), Some("browser-worker (enforce)\n")),
            Ok(false)
        );
        assert!(apparmor_restricts_for(Some("yes"), None).is_err());
    }

    #[test]
    fn launcher_failures_tell_creation_refused_from_not_loopback_only() {
        let created = classify_launcher_failure(
            "setup",
            "the namespace could not be made: writing /proc/self/uid_map: Operation not permitted (os error 1)",
        );
        assert_eq!(
            created.to_string(),
            "namespace creation refused: the namespace could not be made"
        );
        let refused = classify_launcher_failure(
            "setup",
            "the namespace could not be made: the process that reported it ready was refused: interface eth0 is up; it and the namespace were stopped before the child started",
        );
        assert_eq!(
            refused.to_string(),
            "namespace not loopback-only: netns-run refused the namespace it made"
        );
        let root = classify_launcher_failure("permission_denied", "it runs as root");
        assert_eq!(
            root.to_string(),
            "namespace creation refused: netns-run refused its caller (it runs as root or holds a capability)"
        );
        assert_eq!(
            LaunchRefusal::NotLoopbackOnly("route uses interface eth0".to_string()).to_string(),
            "namespace not loopback-only: route uses interface eth0"
        );
        let long = classify_launcher_failure("setup", &format!("step: {}", "x".repeat(1000)));
        assert_eq!(
            long.to_string(),
            "namespace creation refused: an unrecognised launcher step"
        );
    }

    /// Diagnostics carry no host path, whatever shape the launcher's text gives one: a path with
    /// spaces, one after `=`, a tab or a newline, or a path as the step itself.
    #[test]
    fn launcher_failures_never_carry_host_paths() {
        let cases = [
            (
                "setup",
                "the namespace could not be made: the working folder /home/a b/secret: Permission denied",
            ),
            (
                "setup",
                "the namespace could not be made: could not mask key=/home/a b/secret (os error 2)",
            ),
            (
                "setup",
                "the namespace could not be made: mount failed\t/home/user/secret",
            ),
            (
                "setup",
                "the namespace could not be made: mount failed\n/home/user/secret",
            ),
            (
                "invalid_input",
                "the working folder /home/a b/secret is under the mask /tmp",
            ),
            ("setup", "/home/a b/secret: no such file"),
            (
                "setup",
                "lost the namespace's first child: /home/user/secret; it was stopped",
            ),
        ];
        for (kind, message) in cases {
            let shown = classify_launcher_failure(kind, message).to_string();
            assert!(
                !shown.contains("/home") && !shown.contains("secret") && !shown.contains('/'),
                "{message:?} was shown as {shown:?}"
            );
        }
        assert_eq!(
            classify_launcher_failure(
                "invalid_input",
                "the working folder /home/a b/secret is under the mask /tmp"
            )
            .to_string(),
            "namespace creation refused: an unrecognised launcher step (the launch request could not be followed)"
        );
        assert_eq!(
            classify_launcher_failure(
                "setup",
                "lost the namespace's first child: /home/user/secret; it was stopped"
            )
            .to_string(),
            "namespace creation refused: lost the namespace's first child"
        );
    }

    #[test]
    fn gate_peers_must_descend_from_the_launch_wrapper() {
        let parents = std::collections::HashMap::from([(40, 30), (30, 20), (20, 1), (50, 1)]);
        let parent_of = |pid: u32| parents.get(&pid).copied();
        assert!(descends_from(40, 20, parent_of));
        assert!(descends_from(20, 20, parent_of));
        assert!(!descends_from(50, 20, parent_of));
        assert!(!descends_from(40, 99, parent_of));
        assert!(!descends_from(7, 20, |_| None));
        assert_eq!(
            parent_from_stat("123 (a) b (c)) S 77 123 123 0 -1"),
            Some(77)
        );
        assert_eq!(parent_from_stat("garbage"), None);
    }

    #[test]
    fn a_bound_socket_is_found_by_path_without_connecting() {
        let table = "Num       RefCount Protocol Flags    Type St Inode Path\n\
                     0000000000000000: 00000002 00000000 00010000 0001 01 12345 /home/u/.iii-gate.abcdef/s\n\
                     0000000000000000: 00000002 00000000 00000000 0001 03 12346\n";
        assert!(unix_socket_bound(
            table,
            Path::new("/home/u/.iii-gate.abcdef/s")
        ));
        assert!(!unix_socket_bound(
            table,
            Path::new("/home/u/.iii-gate.zzzzzz/s")
        ));
        assert!(is_gate_receipt("gate-dir"));
        assert!(is_gate_receipt("gate-dir.s-0123"));
        assert!(!is_gate_receipt("gate-dir.s-0123.tmp"));
        assert!(!is_gate_receipt("profile"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn folders_under_namespace_masks_are_refused() {
        assert_eq!(
            masked_in_namespace(Path::new("/tmp/browser-data/profile")),
            Some("/tmp")
        );
        assert_eq!(
            masked_in_namespace(Path::new("/dev/shm/x")),
            Some("/dev/shm")
        );
        assert!(masked_in_namespace(Path::new("/var/run/x")).is_some());
        assert_eq!(
            masked_in_namespace(Path::new("/home/someone/.local/share")),
            None
        );
        assert!(
            masked_folder_issue("the data directory", Path::new("/tmp/data"))
                .unwrap()
                .contains("/tmp")
        );
    }

    #[test]
    fn gate_messages_round_trip_and_refuse_unknown_fields() {
        let failed = GateMessage::LaunchFailed {
            kind: "setup".to_string(),
            message: "the namespace could not be made: no".to_string(),
        };
        let bytes = serde_json::to_vec(&failed).unwrap();
        assert_eq!(
            serde_json::from_slice::<GateMessage>(&bytes).unwrap(),
            failed
        );
        let observed = GateMessage::Observation(observation(&[("lo", true, true)], &["lo"]));
        let bytes = serde_json::to_vec(&observed).unwrap();
        assert_eq!(
            serde_json::from_slice::<GateMessage>(&bytes).unwrap(),
            observed
        );
        assert!(
            serde_json::from_str::<GateMessage>(
                r#"{"launch_failed":{"kind":"a","message":"b","x":1}}"#
            )
            .is_err()
        );
    }

    /// The doctor-during-launch case: diagnostics must leave a live gate alone, and a connection
    /// from outside the launch (here the test process, which does not descend from the launcher)
    /// must never take the launch's one report.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn diagnostics_and_stray_connections_never_take_the_launch_report() {
        use std::io::Write;
        let data = std::env::temp_dir().join(format!("browser-gate-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&data).unwrap();
        let gate = ExecGate::bind(&data, SHARED_RECEIPT).unwrap();
        assert!(remove_recorded_gates(&data).unwrap().is_empty());
        assert!(gate.path().exists(), "diagnostics removed a live gate");

        let mut stray = std::os::unix::net::UnixStream::connect(gate.path()).unwrap();
        let frame = serde_json::to_vec(&GateMessage::LaunchFailed {
            kind: "setup".to_string(),
            message: "stray: not from the launch".to_string(),
        })
        .unwrap();
        stray
            .write_all(&(frame.len() as u32).to_be_bytes())
            .unwrap();
        stray.write_all(&frame).unwrap();

        let script = "import json,socket,struct,sys\n\
            s=socket.socket(socket.AF_UNIX)\n\
            s.connect(sys.argv[1])\n\
            b=json.dumps({'launch_failed':{'kind':'setup','message':'the namespace could not be made: from the launch'}}).encode()\n\
            s.sendall(struct.pack('>I',len(b))+b)\n\
            s.recv(1)\n";
        let mut launcher = std::process::Command::new("python3")
            .args(["-c", script])
            .arg(gate.path())
            .spawn()
            .expect("python3 stands in for the launch wrapper");
        let launcher_pid = launcher.id();
        let outcome = gate
            .receive_report(0, &move || Some(launcher_pid))
            .await
            .expect("the launch's report");
        match outcome {
            GateOutcome::Refused(refusal) => assert_eq!(
                refusal.to_string(),
                "namespace creation refused: the namespace could not be made"
            ),
            GateOutcome::Report(_) => panic!("expected the launcher's failure report"),
        }
        drop(gate);
        let _ = launcher.wait();
        drop(stray);
        assert!(remove_recorded_gates(&data).unwrap().is_empty());
        std::fs::remove_dir_all(data).unwrap();
    }
}
