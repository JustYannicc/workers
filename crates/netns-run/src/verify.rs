//! What the outer launcher checks for itself, trusting nothing the namespace reports: that its
//! caller holds no privilege, and that the process which said the namespace is ready is the
//! namespace's first process, in namespaces of its own whose only network interface is `lo`.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Refuses a caller that is root or holds any capability: the namespace's root is mapped to the
/// caller's uid, so for root it would be the host's root and the child would own every
/// root-owned file; a capability would be the caller's to keep while the launcher runs.
/// `PermissionDenied`, with why; an unreadable `/proc/self/status` refuses too.
pub fn caller() -> std::io::Result<()> {
    let refuse = |why: String| std::io::Error::new(std::io::ErrorKind::PermissionDenied, why);
    // SAFETY: geteuid(2) cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        return Err(refuse(
            "it runs as root (effective uid 0): the namespace's root would be the host's root and own every root-owned file; run it as an unprivileged user"
                .to_string(),
        ));
    }
    let status = std::fs::read_to_string("/proc/self/status")
        .map_err(|error| refuse(format!("its own capabilities cannot be read: {error}")))?;
    let effective = status
        .lines()
        .find_map(|line| line.strip_prefix("CapEff:"))
        .and_then(|value| u64::from_str_radix(value.trim(), 16).ok())
        .ok_or_else(|| refuse("its own capabilities cannot be read".to_string()))?;
    if effective != 0 {
        return Err(refuse(format!(
            "it holds capabilities (CapEff {effective:016x}); run it with none"
        )));
    }
    Ok(())
}

/// The kinds of namespace the first process must hold of its own.
const KINDS: [&str; 4] = ["user", "net", "mnt", "pid"];

/// The device and inode of a namespace file.
fn identity(path: &Path) -> Result<(u64, u64), String> {
    std::fs::metadata(path)
        .map(|m| (m.dev(), m.ino()))
        .map_err(|error| format!("{} cannot be read: {error}", path.display()))
}

/// The parent of `pid`, from `/proc/<pid>/stat` (the field after the command's closing `)`).
fn parent_of(pid: libc::pid_t) -> Result<libc::pid_t, String> {
    let path = format!("/proc/{pid}/stat");
    let stat = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    stat.rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().nth(1)?.parse().ok())
        .ok_or_else(|| format!("{path} has no parent"))
}

/// The network interfaces `pid` sees, from `/proc/<pid>/net/dev`.
fn interfaces(pid: libc::pid_t) -> Result<Vec<String>, String> {
    let path = format!("/proc/{pid}/net/dev");
    let dev = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    Ok(dev
        .lines()
        .skip(2)
        .filter_map(|line| Some(line.split_once(':')?.0.trim().to_string()))
        .collect())
}

/// Checks the process `pid`, which said the namespace is ready, before anything relies on it:
/// it is a child of `parent` (the process the launcher started), each of its user, network,
/// mount and pid namespaces differs from this process's, and `lo` is the only interface of its
/// network namespace. Any answer it cannot read is a refusal.
pub fn namespace(pid: libc::pid_t, parent: libc::pid_t) -> Result<(), String> {
    let actual = parent_of(pid)?;
    if actual != parent {
        return Err(format!(
            "pid {pid} is a child of {actual}, not of the launcher's own {parent}"
        ));
    }
    for kind in KINDS {
        let own = identity(&Path::new("/proc/self/ns").join(kind))?;
        let theirs = identity(&Path::new(&format!("/proc/{pid}/ns")).join(kind))?;
        if own == theirs {
            return Err(format!("pid {pid} shares this process's {kind} namespace"));
        }
    }
    let seen = interfaces(pid)?;
    if seen != ["lo"] {
        return Err(format!(
            "pid {pid}'s network namespace has {seen:?}, not only lo"
        ));
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    // SAFETY: getpid(2) and getppid(2) cannot fail.
    fn own() -> (libc::pid_t, libc::pid_t) {
        unsafe { (libc::getpid(), libc::getppid()) }
    }

    #[test]
    fn a_process_in_the_launchers_own_namespaces_is_refused() {
        let (pid, parent) = own();
        let refused = namespace(pid, parent).unwrap_err();
        assert!(
            refused.contains("shares this process's user namespace"),
            "{refused}"
        );
        // Not a child of the process the launcher started.
        assert!(
            namespace(pid, parent + 1)
                .unwrap_err()
                .contains("not of the launcher")
        );
        // One that is gone cannot be read, and is refused.
        assert!(namespace(i32::MAX - 1, parent).is_err());
    }

    #[test]
    fn a_process_in_namespaces_of_its_own_with_only_lo_passes() {
        // `unshare` forks the process that is in the new pid namespace: its child.
        let Ok(mut unshare) = Command::new("unshare")
            .args([
                "--user",
                "--map-root-user",
                "--net",
                "--mount",
                "--pid",
                "--fork",
            ])
            .args(["sleep", "20"])
            .stderr(Stdio::null())
            .spawn()
        else {
            eprintln!("skipped: no unshare");
            return;
        };
        let started = std::time::Instant::now();
        let inside = loop {
            let children =
                std::fs::read_to_string(format!("/proc/{0}/task/{0}/children", unshare.id()))
                    .unwrap_or_default();
            if let Some(pid) = children.split_whitespace().next() {
                break Some(pid.parse::<libc::pid_t>().unwrap());
            }
            if started.elapsed() > std::time::Duration::from_secs(5) {
                break None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let result = inside.map(|pid| namespace(pid, unshare.id() as libc::pid_t));
        let _ = unshare.kill();
        let _ = unshare.wait();
        match result {
            None => eprintln!("skipped: this host refuses unprivileged user namespaces"),
            Some(result) => assert_eq!(result, Ok(())),
        }
    }

    #[test]
    fn a_caller_without_privilege_passes() {
        // SAFETY: geteuid(2) cannot fail.
        if unsafe { libc::geteuid() } == 0 {
            assert_eq!(
                caller().unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        } else {
            caller().unwrap();
        }
    }
}
