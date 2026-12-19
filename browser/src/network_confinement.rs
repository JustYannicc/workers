//! Evidence that the running Chromium was launched in a loopback-only network namespace.
//!
//! The in-namespace launcher reads link state and routes before it execs Chromium. `exec` keeps
//! the same PID and network namespace, and netns-run removes the child's capabilities before
//! starting it. The worker keeps that observation with the process it launched; it never treats
//! a config value as proof.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
#[cfg(any(target_os = "linux", test))]
use std::io;
#[cfg(any(target_os = "linux", test))]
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
pub(crate) fn launcher_prerequisite_issue_for(
    os: &str,
    effective_uid: u32,
    capabilities: Option<(u64, u64)>,
    max_user_namespaces: Option<u64>,
    unprivileged_userns_clone: Result<Option<bool>, String>,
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
        Ok(Some(false)) => Some("the kernel disables unprivileged user namespaces".to_string()),
        Err(reason) => Some(reason),
        _ => None,
    }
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
    launcher_prerequisite_issue_for(
        "linux",
        effective_uid,
        capabilities,
        max_user_namespaces,
        unprivileged_userns_clone,
    )
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn chromium_launch_prerequisite_issue() -> Option<String> {
    launcher_prerequisite_issue_for(std::env::consts::OS, 1, Some((0, 0)), None, Ok(None))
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

#[cfg(target_os = "linux")]
impl ExecGate {
    pub(crate) fn bind(data_dir: &Path) -> io::Result<Self> {
        if let Some(path) = remove_recorded_gate(data_dir)? {
            return Err(io::Error::other(format!(
                "recorded Chromium gate directory was left in place: {path}"
            )));
        }
        let home = checked_home()?;
        let directory = create_gate_directory(&home)?;
        let path = directory.join("s");
        let receipt = data_dir.join("gate-dir");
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

    pub(crate) async fn receive_report(
        &self,
        worker_namespace_inode: u64,
    ) -> io::Result<GateReport> {
        let (mut stream, _) = self.listener.accept().await?;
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
        let observation: Observation = serde_json::from_slice(&bytes).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("namespace launcher report is invalid: {error}"),
            )
        })?;
        let status = NetworkConfinement::from_observation(observation, worker_namespace_inode);
        Ok(GateReport { status, stream })
    }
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
    let metadata = std::fs::metadata(&path)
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
    let temporary = receipt.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    writeln!(file, "{}", directory.display())?;
    file.sync_all()?;
    std::fs::rename(temporary, receipt)
}

/// Remove only the one gate directory named in this worker's receipt. Returns a path when it
/// was retained because it failed a safety check or still had a live socket.
#[cfg(target_os = "linux")]
pub(crate) fn remove_recorded_gate(data_dir: &Path) -> io::Result<Option<String>> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    let receipt = data_dir.join("gate-dir");
    let text = match std::fs::read_to_string(&receipt) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let path = Path::new(text.trim());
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
    match std::os::unix::net::UnixStream::connect(entry.path()) {
        Ok(_) => return Ok(Some(path.display().to_string())),
        Err(error) if error.raw_os_error() == Some(libc::ECONNREFUSED) => {}
        Err(_) => return Ok(Some(path.display().to_string())),
    }
    std::fs::remove_file(entry.path())?;
    std::fs::remove_dir(path)?;
    let _ = std::fs::remove_file(receipt);
    Ok(None)
}

/// Called by the internal exec wrapper after `netns-run` has made the namespace and before it
/// replaces itself with Chromium.
#[cfg(target_os = "linux")]
pub(crate) fn report_and_wait(gate_path: &Path) -> io::Result<()> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    let observation = observe_current()?;
    let bytes = serde_json::to_vec(&observation)
        .map_err(|error| io::Error::other(format!("serializing launcher observation: {error}")))?;
    let length = u32::try_from(bytes.len()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "launcher observation is too large",
        )
    })?;
    let mut stream = UnixStream::connect(gate_path)?;
    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(&bytes)?;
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
        assert_eq!(remove_recorded_gate(&data).unwrap(), None);
        assert!(!stale.exists());

        let unrecorded = create_gate_directory(&home).unwrap();
        assert_eq!(remove_recorded_gate(&data).unwrap(), None);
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
            remove_recorded_gate(&data).unwrap().as_deref(),
            Some(live.to_str().unwrap())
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
            remove_recorded_gate(&data).unwrap().as_deref(),
            Some(extra.to_str().unwrap())
        );
        drop(std::fs::remove_file(extra.join("s")));
        std::fs::remove_file(extra.join("extra")).unwrap();
        std::fs::remove_dir(extra).unwrap();

        let wrong_mode = create_gate_directory(&home).unwrap();
        std::os::unix::fs::symlink("missing", wrong_mode.join("s")).unwrap();
        std::fs::set_permissions(&wrong_mode, std::fs::Permissions::from_mode(0o750)).unwrap();
        std::fs::write(data.join("gate-dir"), format!("{}\n", wrong_mode.display())).unwrap();
        assert_eq!(
            remove_recorded_gate(&data).unwrap().as_deref(),
            Some(wrong_mode.to_str().unwrap())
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
            launcher_prerequisite_issue_for("macos", 501, no_caps, Some(1), Ok(None))
                .unwrap()
                .contains("requires Linux")
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 0, no_caps, Some(1), Ok(None))
                .unwrap()
                .contains("root")
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, Some((0, 1)), Some(1), Ok(None))
                .unwrap()
                .contains("capabilities")
        );
        assert!(launcher_prerequisite_issue_for("linux", 1000, None, Some(1), Ok(None)).is_some());
        assert!(launcher_prerequisite_issue_for("linux", 1000, no_caps, None, Ok(None)).is_some());
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, no_caps, Some(0), Ok(None))
                .unwrap()
                .contains("disables user namespaces")
        );
        assert!(
            launcher_prerequisite_issue_for("linux", 1000, no_caps, Some(1), Ok(Some(false)))
                .unwrap()
                .contains("disables unprivileged user namespaces")
        );
        assert_eq!(
            launcher_prerequisite_issue_for("linux", 1000, no_caps, Some(1), Ok(Some(true))),
            None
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
}
