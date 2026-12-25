//! Linux listening sockets: LISTEN rows of `/proc/net/tcp{,6}` give socket
//! inodes, and `/proc/<pid>/fd/*` links (`socket:[<inode>]`) give their
//! owners. Only this user's processes have readable fd tables; of the others
//! there is the port and nothing else.
//!
//! Reading every fd link of every process is the expensive part, so owners
//! are cached by inode and the fd walk only runs when a LISTEN inode has no
//! live cached owner.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{AddressFamily, ForeignPort, ProcTable, SocketListener, parse_proc_net_tcp};

fn current_uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

fn socket_inodes(pid: u32) -> Vec<u64> {
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let target = std::fs::read_link(entry.path()).ok()?;
            let target = target.to_str()?;
            target
                .strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse()
                .ok()
        })
        .collect()
}

pub fn open_files(pids: &[u32], keep: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = pids
        .iter()
        .filter_map(|pid| std::fs::read_dir(format!("/proc/{pid}/fd")).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| std::fs::read_link(entry.path()).ok())
        .filter(|target| target.is_absolute() && keep(target))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The whole environment `pid` was started with.
pub fn environ(pid: u32) -> Option<Vec<String>> {
    let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    Some(
        environ
            .split(|byte| *byte == 0)
            .map(|entry| String::from_utf8_lossy(entry).into_owned())
            .collect(),
    )
}

pub fn same_user(pid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(format!("/proc/{pid}")).is_ok_and(|meta| meta.uid() == current_uid())
}

/// Field `index` after the name in `/proc/<pid>/stat`, `0` being the state.
/// The name may hold spaces and parentheses, so the fields are counted after
/// its closing one.
fn stat_field(pid: u32, index: usize) -> Option<String> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(index).map(str::to_string)
}

pub fn parent(pid: u32) -> Option<u32> {
    stat_field(pid, 1)?.parse().ok()
}

/// `starttime`, field 22 of the whole line.
pub fn start_ticks(pid: u32) -> Option<u64> {
    stat_field(pid, 19)?.parse().ok()
}

/// Whether `pid` has a controlling terminal (`tty_nr`).
pub fn has_terminal(pid: u32) -> bool {
    stat_field(pid, 4).is_some_and(|tty| tty != "0")
}

/// The processes of group `group`, without the ended ones nobody has waited
/// for yet.
pub fn group_members(group: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .filter(|pid| {
            super::process_group(*pid) == Some(group)
                && stat_field(*pid, 0).is_some_and(|state| state != "Z" && state != "X")
        })
        .collect()
}

pub fn listeners(
    table: &ProcTable,
    owners: &mut HashMap<u64, u32>,
) -> Result<(Vec<SocketListener>, Vec<ForeignPort>), String> {
    let uid = current_uid();
    let mut rows = Vec::new();
    for (path, family) in [
        ("/proc/net/tcp", AddressFamily::Ipv4),
        ("/proc/net/tcp6", AddressFamily::Ipv6),
    ] {
        match std::fs::read_to_string(path) {
            Ok(content) => rows.extend(parse_proc_net_tcp(&content, family)),
            Err(error) if family == AddressFamily::Ipv6 => {
                tracing::debug!(%error, "no IPv6 socket table");
            }
            Err(error) => return Err(format!("cannot read {path}: {error}")),
        }
    }
    let (rows, foreign): (Vec<_>, Vec<_>) =
        rows.into_iter().partition(|row| uid == 0 || row.uid == uid);
    let foreign = foreign
        .into_iter()
        .map(|row| ForeignPort {
            port: row.port,
            address: row.address,
        })
        .collect();

    let live: HashSet<u64> = rows.iter().map(|row| row.inode).collect();
    owners.retain(|inode, pid| live.contains(inode) && table.get(*pid).is_some());
    if live.iter().any(|inode| !owners.contains_key(inode)) {
        owners.clear();
        for proc in table.iter() {
            for inode in socket_inodes(proc.pid) {
                if live.contains(&inode) {
                    // A socket inherited across fork shows up in several fd
                    // tables; the lowest pid is the one that opened it.
                    owners
                        .entry(inode)
                        .and_modify(|owner| *owner = (*owner).min(proc.pid))
                        .or_insert(proc.pid);
                }
            }
        }
    }

    let mut out: Vec<SocketListener> = rows
        .into_iter()
        .filter_map(|row| {
            Some(SocketListener {
                pid: *owners.get(&row.inode)?,
                port: row.port,
                address: row.address,
                family: row.family,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        (a.port, a.family as u8, &a.address).cmp(&(b.port, b.family as u8, &b.address))
    });
    out.dedup();
    Ok((out, foreign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_socket_this_test_listens_on() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let mut scanner = super::super::Scanner::new();
        let table = scanner.processes();
        let mut owners = HashMap::new();
        let (found, foreign) = listeners(&table, &mut owners).unwrap();
        let mine = found
            .iter()
            .find(|listener| listener.port == port)
            .expect("the test's own listener is reported");
        assert_eq!(mine.pid, std::process::id());
        assert_eq!(mine.address, "127.0.0.1");
        assert!(foreign.iter().all(|other| other.port != port));
        // A second scan reuses the cached owners.
        let (again, _) = listeners(&table, &mut owners).unwrap();
        assert!(again.iter().any(|listener| listener.port == port));
    }

    #[test]
    fn reads_this_process_files_environment_and_start() {
        let path =
            std::env::temp_dir().join(format!("tmux-open-files-{}.jsonl", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        let found = open_files(&[std::process::id()], |p| p == path.as_path());
        drop(file);
        let _ = std::fs::remove_file(&path);
        assert_eq!(found, vec![path]);

        assert_eq!(
            super::super::environ_var(std::process::id(), "PATH"),
            std::env::var("PATH").ok()
        );
        assert_eq!(
            super::super::environ_var(std::process::id(), "TMUX_WORKER_NO_SUCH_VAR"),
            None
        );
        assert!(start_ticks(std::process::id()).is_some_and(|ticks| ticks > 0));
    }
}
