//! What the inner launcher does to its namespace before the child starts, as the namespace's
//! root, and then gives up: the root of capabilities over it.
//!
//! - Mounts stop propagating ([`private_mounts`]), and empty private folders cover every place
//!   a same-user socket or file of another process or of the host could be opened by path
//!   ([`mask`]): [`crate::BUILT_IN_MASKS`] and each of [`crate::NetnsSpec::masks`], each mounted
//!   on the path it names, never through a symlink.
//! - `/proc` is the pid namespace's own ([`proc`]): it shows only the namespace's processes.
//! - `/dev/mqueue` gets a fresh `mqueue` of the namespace's own IPC namespace ([`mqueue`]), so
//!   the host's POSIX message queues are not listed there; System V IPC is the namespace's own
//!   already.
//! - `/dev/pts` gets a fresh `devpts` of its own, with `/dev/ptmx` its multiplexer ([`devpts`]):
//!   the host's terminals are not there to open, and the child's are its own.
//! - `/sys/fs/cgroup` is covered by an empty read-only folder ([`cgroups`]): the caller's
//!   delegated cgroup tree (under `systemd --user`, its own unit's and its siblings') cannot be
//!   written, so the child cannot kill, freeze or starve them.
//! - The namespace's loopback comes up ([`loopback_up`]), and any uid of it may listen on a port
//!   below 1024 there ([`unprivileged_ports`]).
//! - Nested namespaces are capped ([`namespace_limits`]): none of any kind by default, since a
//!   nested user namespace holds capabilities again (over namespaces of its own only); a bounded
//!   number with [`crate::NetnsSpec::nested_userns`].
//! - Every capability goes, for good ([`drop_privileges`]), and the launcher can no longer be
//!   traced or have its descriptors opened by the child, which runs as the same user.

use std::path::Path;

use crate::nofollow;
use crate::spec::{Mask, NESTED_LIMIT, SCRATCH};

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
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

/// Covers a folder with an empty private `tmpfs`, or a file with `/dev/null`. The target is
/// opened without following a symlink anywhere along its path ([`crate::nofollow`]) and mounted
/// on through `/proc/self/fd/<n>`, so a component swapped for a link since the path was checked
/// is refused, not followed.
pub fn mask(mask: &Mask) -> std::io::Result<()> {
    let opened = nofollow::open(&mask.path)?;
    let target = nofollow::proc_path(&opened);
    let flags = libc::MS_NOSUID | libc::MS_NODEV;
    // SAFETY: mount(2) with NUL-terminated strings that outlive the call; `opened` stays open
    // until it returns.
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
    drop(opened);
    Ok(())
}

/// Mounts the pid namespace's own `/proc`, as `unshare --mount-proc` does.
pub fn proc() -> std::io::Result<()> {
    // SAFETY: mount(2) with static NUL-terminated strings and no data.
    let done = unsafe {
        libc::mount(
            c"proc".as_ptr(),
            c"/proc".as_ptr(),
            c"proc".as_ptr(),
            libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
            std::ptr::null(),
        )
    };
    if done != 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Mounts a fresh `devpts` over `/dev/pts`, when it exists, and binds its `ptmx` over
/// `/dev/ptmx`, where that exists: terminals opened inside are this instance's, and the host's
/// are not listed or opened by path.
pub fn devpts() -> std::io::Result<()> {
    if !Path::new("/dev/pts").is_dir() {
        return Ok(());
    }
    // SAFETY: mount(2) with static NUL-terminated strings and options.
    unsafe {
        if libc::mount(
            c"devpts".as_ptr(),
            c"/dev/pts".as_ptr(),
            c"devpts".as_ptr(),
            libc::MS_NOSUID | libc::MS_NOEXEC,
            c"newinstance,ptmxmode=0666,mode=0620".as_ptr().cast(),
        ) != 0
        {
            return Err(last_error());
        }
        // A link to `pts/ptmx`, as in most containers, already leads to the new one.
        let link = std::fs::symlink_metadata("/dev/ptmx").map(|m| m.file_type().is_symlink());
        if matches!(link, Ok(false))
            && libc::mount(
                c"/dev/pts/ptmx".as_ptr(),
                c"/dev/ptmx".as_ptr(),
                std::ptr::null(),
                libc::MS_BIND,
                std::ptr::null(),
            ) != 0
        {
            return Err(last_error());
        }
    }
    Ok(())
}

/// Covers `/sys/fs/cgroup`, when it is a folder, with an empty read-only `tmpfs`.
pub fn cgroups() -> std::io::Result<()> {
    if !Path::new("/sys/fs/cgroup").is_dir() {
        return Ok(());
    }
    // SAFETY: mount(2) with static NUL-terminated strings and options.
    let done = unsafe {
        libc::mount(
            c"tmpfs".as_ptr(),
            c"/sys/fs/cgroup".as_ptr(),
            c"tmpfs".as_ptr(),
            libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
            c"mode=0555".as_ptr().cast(),
        )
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

/// Lets any uid of the namespace listen on any port of its loopback
/// (`net.ipv4.ip_unprivileged_port_start` to 0, a setting of the network namespace, which this
/// one owns): a dynamic forward is bound after every capability is gone, and a port below 1024
/// would otherwise be refused. Nothing outside the namespace listens on its loopback. A kernel
/// without the setting (before 4.11) is left as it is.
pub fn unprivileged_ports() -> std::io::Result<()> {
    match std::fs::write("/proc/sys/net/ipv4/ip_unprivileged_port_start", "0") {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The kinds of namespace whose limits [`namespace_limits`] sets besides the user one.
const OTHER_KINDS: [&str; 6] = ["mnt", "net", "pid", "ipc", "uts", "time"];

/// Caps the namespaces that can be made inside this one: its limits
/// (`/proc/sys/user/max_*_namespaces`, which belong to the user namespace that reads them and
/// bound every namespace below it) go to 0, or to [`NESTED_LIMIT`] with `nested`. Cgroup
/// namespaces stay at 0 in both: in one of its own a nested root could mount the cgroup tree it
/// runs in, which its uid owns under a delegated `systemd --user`. The user namespace's limit is
/// required; each other is set where the kernel has it, and one there that cannot be set fails.
pub fn namespace_limits(nested: bool) -> std::io::Result<()> {
    let limit = if nested { NESTED_LIMIT } else { 0 }.to_string();
    std::fs::write("/proc/sys/user/max_user_namespaces", &limit)?;
    let kinds = OTHER_KINDS.iter().map(|kind| (*kind, limit.as_str()));
    for (kind, limit) in kinds.chain([("cgroup", "0")]) {
        match std::fs::write(format!("/proc/sys/user/max_{kind}_namespaces"), limit) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(std::io::Error::new(
                    error.kind(),
                    format!("max_{kind}_namespaces: {error}"),
                ));
            }
            _ => {}
        }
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
