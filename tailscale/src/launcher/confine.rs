//! What the inner launcher does to its namespace before the worker starts, as the namespace's
//! root, and then gives up: the root of capabilities over it.
//!
//! - Mounts stop propagating ([`private_mounts`]), and empty private folders cover every place
//!   a same-user socket or file of another worker or of the host could be opened by path
//!   ([`mask`]): `/run`, `/var/run`, `/tmp`, `/var/tmp`, `/dev/shm`, `/dev/log` (the host's
//!   syslog socket, under `/dev/null`), the routes' state (their LocalAPI sockets), the
//!   assignments file's folder, and each `--mask`.
//! - `/dev/mqueue` gets a fresh `mqueue` of the namespace's own IPC namespace ([`mqueue`]), so
//!   the host's POSIX message queues are not listed there; System V IPC is the namespace's own
//!   already.
//! - The namespace's loopback comes up ([`loopback_up`]).
//! - No namespace of any kind can be made inside it ([`no_more_namespaces`]): a nested user
//!   namespace would hold capabilities again.
//! - Every capability goes, for good ([`drop_privileges`]), and the launcher can no longer be
//!   traced or have its descriptors opened by the worker, which runs as the same user.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

fn c_path(path: &Path) -> std::io::Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)
}

/// Mounts no longer propagate to or from the host (`mount --make-rprivate /`).
pub fn private_mounts() -> std::io::Result<()> {
    // SAFETY: mount(2) with a static path and no data.
    let done = unsafe {
        libc::mount(
            std::ptr::null(),
            c"/".as_ptr(),
            std::ptr::null(),
            libc::MS_REC | libc::MS_PRIVATE,
            std::ptr::null(),
        )
    };
    if done != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Always masked, when they exist. `/dev/log` is often a link into `/run`, then masked with it.
pub const BUILT_IN: [&str; 6] = [
    "/run", "/var/run", "/tmp", "/var/tmp", "/dev/shm", "/dev/log",
];

/// Folders the worker may use as scratch: their masks take anyone's files (`1777`).
const SCRATCH: [&str; 3] = ["/tmp", "/var/tmp", "/dev/shm"];

/// A path to cover, by its real path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub path: PathBuf,
    pub folder: bool,
}

/// The masks to mount: the built-in ones that exist and every one of `given` (which must
/// exist), by their real paths (so `/var/run` as a link to `/run` is `/run`), without those
/// another one covers.
pub fn masks(given: &[PathBuf]) -> Result<Vec<Mask>, String> {
    let mut all = Vec::new();
    for path in BUILT_IN {
        if let Ok(real) = Path::new(path).canonicalize() {
            all.push(real);
        }
    }
    for path in given {
        let real = path
            .canonicalize()
            .map_err(|error| format!("{} cannot be masked: {error}", path.display()))?;
        if real.parent().is_none() {
            return Err(format!("{} would mask everything", path.display()));
        }
        all.push(real);
    }
    all.sort();
    all.dedup();
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in all {
        if !kept.iter().any(|outer| path.starts_with(outer)) {
            kept.push(path);
        }
    }
    Ok(kept
        .into_iter()
        .map(|path| Mask {
            folder: path.is_dir(),
            path,
        })
        .collect())
}

/// Covers a folder with an empty private `tmpfs`, or a file with `/dev/null`.
pub fn mask(mask: &Mask) -> std::io::Result<()> {
    let target = c_path(&mask.path)?;
    let flags = libc::MS_NOSUID | libc::MS_NODEV;
    // SAFETY: mount(2) with NUL-terminated strings that outlive the call.
    let done = unsafe {
        if mask.folder {
            let scratch = SCRATCH.iter().any(|s| mask.path == Path::new(s));
            let data = if scratch { c"mode=1777" } else { c"mode=0755" };
            libc::mount(
                c"tmpfs".as_ptr(),
                target.as_ptr(),
                c"tmpfs".as_ptr(),
                flags,
                data.as_ptr().cast(),
            )
        } else {
            libc::mount(
                c"/dev/null".as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                libc::MS_BIND,
                std::ptr::null(),
            )
        }
    };
    if done != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Mounts a fresh `mqueue` over `/dev/mqueue`, when it exists: the queues of this namespace's
/// own IPC namespace, which are none, instead of a view of the host's.
pub fn mqueue() -> std::io::Result<()> {
    if !Path::new("/dev/mqueue").is_dir() {
        return Ok(());
    }
    // SAFETY: mount(2) with static NUL-terminated strings and no data.
    let done = unsafe {
        libc::mount(
            c"mqueue".as_ptr(),
            c"/dev/mqueue".as_ptr(),
            c"mqueue".as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
            std::ptr::null(),
        )
    };
    if done != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Sets `lo` up with `SIOCSIFFLAGS`, as `ip link set lo up` does.
pub fn loopback_up() -> std::io::Result<()> {
    // SAFETY: a socket only for ioctl(2), closed before returning; `ifreq` is plain data,
    // zeroed, with its name and flags set as the kernel reads them.
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if fd < 0 {
            return Err(last_error());
        }
        let mut request: libc::ifreq = std::mem::zeroed();
        for (slot, byte) in request.ifr_name.iter_mut().zip(b"lo") {
            *slot = *byte as libc::c_char;
        }
        let mut result = libc::ioctl(fd, libc::SIOCGIFFLAGS as _, &mut request);
        if result >= 0 {
            request.ifr_ifru.ifru_flags |= libc::IFF_UP as libc::c_short;
            result = libc::ioctl(fd, libc::SIOCSIFFLAGS as _, &request);
        }
        let failed = (result < 0).then(last_error);
        libc::close(fd);
        failed.map_or(Ok(()), Err)
    }
}

/// No namespace can be made inside this one: its limits (`/proc/sys/user/max_*_namespaces`,
/// which belong to the user namespace that reads them) go to 0. The user namespace's is
/// required: a nested one would give the worker capabilities over namespaces of its own.
pub fn no_more_namespaces() -> std::io::Result<()> {
    std::fs::write("/proc/sys/user/max_user_namespaces", "0")?;
    for kind in ["mnt", "net", "pid", "ipc", "uts", "cgroup", "time"] {
        let _ = std::fs::write(format!("/proc/sys/user/max_{kind}_namespaces"), "0");
    }
    Ok(())
}

const SECBIT_NOROOT: libc::c_ulong = 1 << 0;
const SECBIT_NOROOT_LOCKED: libc::c_ulong = 1 << 1;
const SECBIT_NO_SETUID_FIXUP: libc::c_ulong = 1 << 2;
const SECBIT_NO_SETUID_FIXUP_LOCKED: libc::c_ulong = 1 << 3;
const SECBIT_KEEP_CAPS_LOCKED: libc::c_ulong = 1 << 5;
const SECBIT_NO_CAP_AMBIENT_RAISE: libc::c_ulong = 1 << 6;
const SECBIT_NO_CAP_AMBIENT_RAISE_LOCKED: libc::c_ulong = 1 << 7;

/// `_LINUX_CAPABILITY_VERSION_3`.
const CAPABILITY_V3: u32 = 0x2008_0522;

#[repr(C)]
struct CapHeader {
    version: u32,
    pid: libc::c_int,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CapData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

/// Gives up every capability for good, on this thread, which must be the only one: whatever it
/// starts inherits the same. The bounding set loses every capability, securebits are locked so
/// that running a program as uid 0 grants none, ambient capabilities are cleared, effective,
/// permitted and inheritable go to zero, `no_new_privs` is set, and the process stops being
/// dumpable, so a process of the same user cannot trace it or open its descriptors. Then it
/// checks `/proc/self/status` says so.
pub fn drop_privileges() -> Result<(), String> {
    let step = |what: &str, result: libc::c_int| {
        if result != 0 {
            return Err(format!("{what}: {}", last_error()));
        }
        Ok(())
    };
    let bits = SECBIT_NOROOT
        | SECBIT_NOROOT_LOCKED
        | SECBIT_NO_SETUID_FIXUP
        | SECBIT_NO_SETUID_FIXUP_LOCKED
        | SECBIT_KEEP_CAPS_LOCKED
        | SECBIT_NO_CAP_AMBIENT_RAISE
        | SECBIT_NO_CAP_AMBIENT_RAISE_LOCKED;
    let last = std::fs::read_to_string("/proc/sys/kernel/cap_last_cap")
        .ok()
        .and_then(|s| s.trim().parse::<libc::c_ulong>().ok())
        .unwrap_or(63);
    // SAFETY: prctl(2) and capset(2) with integer arguments and structs that outlive the calls.
    unsafe {
        step(
            "securebits",
            libc::prctl(libc::PR_SET_SECUREBITS, bits, 0, 0, 0),
        )?;
        for cap in 0..=last {
            if libc::prctl(libc::PR_CAPBSET_DROP, cap, 0, 0, 0) != 0 {
                // Past the last capability this kernel knows.
                if last_error().raw_os_error() == Some(libc::EINVAL) {
                    break;
                }
                return Err(format!("the bounding set: {}", last_error()));
            }
        }
        step(
            "ambient capabilities",
            libc::prctl(
                libc::PR_CAP_AMBIENT,
                libc::PR_CAP_AMBIENT_CLEAR_ALL as libc::c_ulong,
                0,
                0,
                0,
            ),
        )?;
        let header = CapHeader {
            version: CAPABILITY_V3,
            pid: 0,
        };
        let data = [CapData::default(); 2];
        step(
            "capabilities",
            libc::syscall(libc::SYS_capset, &raw const header, data.as_ptr()) as libc::c_int,
        )?;
        step(
            "no_new_privs",
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0),
        )?;
        step("dumpable", libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0))?;
    }
    let status = std::fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .map(str::trim)
            .unwrap_or_default()
            .to_string()
    };
    for name in ["CapInh:", "CapPrm:", "CapEff:", "CapBnd:", "CapAmb:"] {
        let value = field(name);
        if value.is_empty() || !value.trim_start_matches('0').is_empty() {
            return Err(format!(
                "{name} is `{value}` after dropping every capability"
            ));
        }
    }
    if field("NoNewPrivs:") != "1" {
        return Err("no_new_privs did not take".to_string());
    }
    Ok(())
}
