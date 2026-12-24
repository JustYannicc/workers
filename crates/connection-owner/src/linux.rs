//! `/proc`: the connection's row says which socket it is, and each process's
//! open files who has it.

use std::fs;
use std::io;
use std::net::SocketAddrV4;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

use crate::{Connection, Started, Why};

const ESTABLISHED: &str = "01";

pub(crate) fn holders(connection: &Connection, network: Option<u32>) -> Result<Vec<u32>, Why> {
    let of = network.map_or("self".to_string(), |pid| pid.to_string());
    let table = fs::read_to_string(format!("/proc/{of}/net/tcp"))
        .map_err(|error| Why(format!("the table of connections can't be read: {error}")))?;
    let socket = socket(&table, connection)?;
    let link = format!("socket:[{socket}]");
    let mut holders: Vec<u32> = pids()
        .filter(|pid| has(*pid, &link).unwrap_or(false))
        .collect();
    holders.sort_unstable();
    Ok(holders)
}

/// The number of their end's socket. Our own end has to be in the same table:
/// another network can have a connection between the same addresses.
pub(crate) fn socket(table: &str, connection: &Connection) -> Result<u64, Why> {
    let row = |local: SocketAddrV4, remote: SocketAddrV4| {
        let (local, remote) = (shown(local), shown(remote));
        table.lines().skip(1).find_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let ours = fields.get(1..4)? == [local.as_str(), remote.as_str(), ESTABLISHED];
            ours.then(|| fields.get(9)?.parse::<u64>().ok()).flatten()
        })
    };
    if row(connection.ours, connection.theirs) != Some(connection.our_socket) {
        return Err(Why(
            "it is not open here any more, or in another network".into()
        ));
    }
    row(connection.theirs, connection.ours)
        .filter(|socket| *socket != 0)
        .ok_or_else(|| Why("its other end is closed".into()))
}

/// An address as the table shows it: the number as this computer keeps it.
fn shown(address: SocketAddrV4) -> String {
    let ip = u32::from_ne_bytes(address.ip().octets());
    format!("{ip:08X}:{:04X}", address.port())
}

fn pids() -> impl Iterator<Item = u32> {
    let processes = fs::read_dir("/proc").into_iter().flatten().flatten();
    processes.filter_map(|entry| entry.file_name().to_str()?.parse().ok())
}

fn has(pid: u32, link: &str) -> io::Result<bool> {
    for file in fs::read_dir(format!("/proc/{pid}/fd"))? {
        // A file closed since the folder was read is none.
        if fs::read_link(file?.path()).is_ok_and(|to| to.as_os_str() == link) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The fields of `/proc/<pid>/stat` after the program's name, which may hold
/// anything: the state is the first.
fn stat(pid: u32) -> Option<Vec<String>> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, fields) = stat.rsplit_once(')')?;
    Some(fields.split_whitespace().map(str::to_string).collect())
}

pub(crate) fn started(pid: u32) -> Option<Started> {
    // The 22nd field, of which the first two are gone.
    stat(pid)?.get(19).cloned().map(Started)
}

pub(crate) fn said(started: &Started) -> Option<String> {
    Some(started.0.clone())
}

/// Each process with its parent.
pub(crate) fn parents() -> Vec<(u32, u32)> {
    pids()
        .filter_map(|pid| Some((pid, stat(pid)?.get(1)?.parse().ok()?)))
        .collect()
}

pub(crate) fn runs(pid: u32, program: &Path) -> bool {
    let file = |path: &Path| fs::metadata(path).ok().map(|file| (file.dev(), file.ino()));
    let running = file(Path::new(&format!("/proc/{pid}/exe")));
    running.is_some() && running == file(program)
}
