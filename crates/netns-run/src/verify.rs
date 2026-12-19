//! What the outer launcher checks for itself, trusting nothing the namespace reports: that its
//! caller holds no privilege, and that the process which said the namespace is ready is the
//! namespace's first process, in namespaces of its own where `lo` is the only network interface
//! that is up or holds an address.

use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::links;

/// Refuses a caller that is root or holds any capability: the namespace's root is mapped to the
/// caller's uid, so for root it would be the host's root and the child would own every
/// root-owned file; a capability would be the caller's to keep while the launcher runs.
/// A permitted capability counts as one held: the caller could make it effective at will.
/// `PermissionDenied`, with why; an unreadable `/proc/self/status` refuses too.
pub fn caller() -> std::io::Result<()> {
    // SAFETY: geteuid(2) cannot fail.
    let euid = unsafe { libc::geteuid() };
    let status = std::fs::read_to_string("/proc/self/status")
        .map_err(|error| format!("its own capabilities cannot be read: {error}"));
    refuse_caller(euid, status.as_deref().map_err(String::clone))
        .map_err(|why| std::io::Error::new(std::io::ErrorKind::PermissionDenied, why))
}

/// Why a caller of effective uid `euid`, whose `/proc/self/status` reads `status`, is refused:
/// root, or any effective or permitted capability (a permitted one can be made effective at
/// will), or a status that cannot be read.
fn refuse_caller(euid: libc::uid_t, status: Result<&str, String>) -> Result<(), String> {
    if euid == 0 {
        return Err(
            "it runs as root (effective uid 0): the namespace's root would be the host's root and own every root-owned file; run it as an unprivileged user"
                .to_string(),
        );
    }
    let status = status?;
    for (field, what) in [("CapEff:", "effective"), ("CapPrm:", "permitted")] {
        let set = status
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|value| u64::from_str_radix(value.trim(), 16).ok())
            .ok_or_else(|| "its own capabilities cannot be read".to_string())?;
        if set != 0 {
            return Err(format!(
                "it holds capabilities ({what}, {} {set:016x}); run it with none",
                field.trim_end_matches(':')
            ));
        }
    }
    Ok(())
}

/// The kinds of namespace the first process must hold of its own.
const KINDS: [&str; 6] = ["user", "net", "mnt", "pid", "ipc", "uts"];

/// A namespace file of another process, opened, so what is checked and what is used next are
/// the same namespace even if the process ends meanwhile.
fn open_namespace(pid: libc::pid_t, kind: &str) -> Result<std::fs::File, String> {
    let path = format!("/proc/{pid}/ns/{kind}");
    std::fs::File::open(&path).map_err(|error| format!("{path} cannot be read: {error}"))
}

/// The device and inode of a namespace.
fn identity(file: &std::fs::File, what: &str) -> Result<(u64, u64), String> {
    file.metadata()
        .map(|m| (m.dev(), m.ino()))
        .map_err(|error| format!("{what} cannot be read: {error}"))
}

/// The parent of `pid`, from `/proc/<pid>/stat` (the field after the command's closing `)`).
fn parent_of(pid: libc::pid_t) -> Result<libc::pid_t, String> {
    let path = format!("/proc/{pid}/stat");
    let stat = std::fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
    stat.rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().nth(1)?.parse().ok())
        .ok_or_else(|| format!("{path} has no parent"))
}

/// The network interfaces `pid` sees, by name only, from `/proc/<pid>/net/dev`.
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
/// mount, pid, IPC and UTS namespaces differs from this process's, and `lo` is the only
/// interface of its network namespace that is up or holds an address ([`links`]). Any answer
/// it cannot read is a refusal.
pub fn namespace(pid: libc::pid_t, parent: libc::pid_t) -> Result<(), String> {
    let child_of = |pid| -> Result<(), String> {
        let actual = parent_of(pid)?;
        if actual != parent {
            return Err(format!(
                "pid {pid} is a child of {actual}, not of the launcher's own {parent}"
            ));
        }
        Ok(())
    };
    child_of(pid)?;
    let mut opened = Vec::new();
    for kind in KINDS {
        let theirs = open_namespace(pid, kind)?;
        let own = std::fs::File::open(Path::new("/proc/self/ns").join(kind))
            .map_err(|error| format!("this process's {kind} namespace cannot be read: {error}"))?;
        if identity(&own, kind)? == identity(&theirs, kind)? {
            return Err(format!("pid {pid} shares this process's {kind} namespace"));
        }
        opened.push(theirs);
    }
    // Still the same process: the namespaces opened are the ones of the child checked above.
    child_of(pid)?;
    let (user, net) = (&opened[0], &opened[1]);
    match links::of(user.as_fd(), net.as_fd()) {
        Ok(links) => links::only_lo(&links)
            .map_err(|why| format!("pid {pid}'s network namespace is not only lo: {why}")),
        // Read by name where the kernel cannot be asked: then only `lo` may be there at all.
        Err(asked) => match interfaces(pid)? {
            seen if seen == ["lo"] => Ok(()),
            seen => Err(format!(
                "pid {pid}'s network namespace has {seen:?}, not only lo, and whether they are up could not be asked ({asked})"
            )),
        },
    }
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

    /// The process `unshare` starts in namespaces of its own (`flags`), once `script` has run
    /// there and said `ready`; `None` where the host refuses them (fails with
    /// `NETNS_RUN_REQUIRE=1`). The guard ends it.
    fn inside(flags: &[&str], script: &str) -> Option<(Ended, libc::pid_t)> {
        use std::io::BufRead;
        let Ok(mut unshare) = Command::new("unshare")
            .args(["--user", "--map-root-user", "--fork"])
            .args(flags)
            .args([
                "sh",
                "-c",
                &format!("{script} && echo ready && exec sleep 20"),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
        else {
            eprintln!("skipped: no unshare");
            return None;
        };
        let mut ready = String::new();
        let out = unshare.stdout.take().unwrap();
        let _ = std::io::BufReader::new(out).read_line(&mut ready);
        let children =
            std::fs::read_to_string(format!("/proc/{0}/task/{0}/children", unshare.id()))
                .unwrap_or_default();
        let pid = children
            .split_whitespace()
            .next()
            .map(|p| p.parse().unwrap());
        let ended = Ended(unshare);
        match (ready.trim(), pid) {
            ("ready", Some(pid)) => Some((ended, pid)),
            _ => {
                assert!(
                    std::env::var("NETNS_RUN_REQUIRE").as_deref() != Ok("1"),
                    "NETNS_RUN_REQUIRE=1, and `{script}` did not run in namespaces of its own"
                );
                eprintln!("skipped: `{script}` did not run in namespaces of its own here");
                None
            }
        }
    }

    struct Ended(std::process::Child);

    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    const ALL: [&str; 5] = ["--net", "--mount", "--pid", "--ipc", "--uts"];

    #[test]
    fn a_process_in_namespaces_of_its_own_with_only_lo_passes() {
        if let Some((guard, pid)) = inside(&ALL, "true") {
            assert_eq!(namespace(pid, guard.0.id() as libc::pid_t), Ok(()));
        }
    }

    #[test]
    fn a_shared_ipc_or_uts_namespace_is_refused() {
        for (missing, kind) in [("--ipc", "ipc"), ("--uts", "uts")] {
            let flags: Vec<&str> = ALL.iter().copied().filter(|f| *f != missing).collect();
            if let Some((guard, pid)) = inside(&flags, "true") {
                let refused = namespace(pid, guard.0.id() as libc::pid_t).unwrap_err();
                assert!(
                    refused.contains(&format!("shares this process's {kind} namespace")),
                    "{refused}"
                );
            }
        }
    }

    #[test]
    fn interfaces_down_without_an_address_pass_and_live_ones_are_refused() {
        // A pair of veth interfaces made inside: devices down with no address pass whatever their
        // kind, not only a host's fallback tunnel devices. Then one up, and one down with an
        // address.
        let pair = "ip link add v0 type veth peer name v1";
        let cases = [
            (pair.to_string(), None),
            (format!("{pair} && ip link set v0 up"), Some("v0 (up")),
            (
                format!("{pair} && ip addr add 10.99.0.1/24 dev v1"),
                Some("v1 (down, 1 address)"),
            ),
        ];
        for (script, refused) in cases {
            let Some((guard, pid)) = inside(&ALL, &script) else {
                continue;
            };
            let result = namespace(pid, guard.0.id() as libc::pid_t);
            match refused {
                None => assert_eq!(result, Ok(()), "{script}"),
                Some(why) => {
                    let error = result.unwrap_err();
                    assert!(
                        error.contains("not only lo") && error.contains(why),
                        "{error}"
                    );
                }
            }
        }
    }

    #[test]
    fn an_answer_longer_than_the_helpers_buffer_is_refused() {
        // The kernel's answer for lo alone is longer than 32 bytes: the helper flags it.
        if let Some((_guard, pid)) = inside(&ALL, "true") {
            let open = |kind: &str| std::fs::File::open(format!("/proc/{pid}/ns/{kind}")).unwrap();
            let (user, net) = (open("user"), open("net"));
            let refused = links::of_reading(user.as_fd(), net.as_fd(), 32).unwrap_err();
            assert!(refused.contains("MSG_TRUNC"), "{refused}");
            // The same namespace, read whole, is only lo.
            let whole = links::of(user.as_fd(), net.as_fd()).unwrap();
            assert_eq!(links::only_lo(&whole), Ok(()), "{whole:?}");
        }
    }

    #[test]
    fn a_root_or_capable_caller_is_refused_by_its_status() {
        let status = |eff: &str, prm: &str| format!("Name:\tx\nCapPrm:\t{prm}\nCapEff:\t{eff}\n");
        let none = "0000000000000000";
        assert_eq!(refuse_caller(1000, Ok(&status(none, none))), Ok(()));
        let permitted = refuse_caller(1000, Ok(&status(none, "0000000000000400"))).unwrap_err();
        assert!(permitted.contains("permitted"), "{permitted}");
        let effective = refuse_caller(1000, Ok(&status("0000000000000400", "0000000000000400")));
        assert!(effective.unwrap_err().contains("effective"));
        assert!(
            refuse_caller(0, Ok(&status(none, none)))
                .unwrap_err()
                .contains("root")
        );
        assert!(refuse_caller(1000, Ok("Name:\tx\n")).is_err());
        assert!(refuse_caller(1000, Err("unreadable".into())).is_err());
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
