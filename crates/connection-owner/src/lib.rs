//! Which process has the other end of a TCP connection over 127.0.0.1. See the
//! README for what it can and can't tell.
//!
//! Everything here blocks: from async code, call it in `spawn_blocking`.

use std::fmt;
use std::net::{SocketAddr, SocketAddrV4};
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use other as system;
#[cfg(test)]
mod tests;

/// Whether this system can say who has a connection. Elsewhere every answer is
/// [`Answer::Unknown`].
pub const SUPPORTED: bool = cfg!(any(target_os = "linux", target_os = "macos"));

/// How long the question is asked again while the answer is not one owner: a
/// child between fork and exec holds a copy of its parent's connections.
const SECOND_LOOK: Duration = Duration::from_millis(200);
const PAUSE: Duration = Duration::from_millis(10);

/// A connection somebody made to a listener of this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    /// The end that is asked about.
    theirs: SocketAddrV4,
    ours: SocketAddrV4,
    /// This process's own end, as the system numbers it: on Linux it has to be
    /// in the same network as theirs.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    our_socket: u64,
}

impl Connection {
    /// `stream` as a listener accepted it.
    #[cfg(unix)]
    pub fn accepted(stream: &impl std::os::fd::AsFd) -> Result<Self, Why> {
        use std::os::unix::fs::MetadataExt as _;
        let read = || {
            let ours = stream.as_fd().try_clone_to_owned()?;
            let socket = std::fs::File::from(ours.try_clone()?).metadata()?.ino();
            let copy = std::net::TcpStream::from(ours);
            Ok((copy.peer_addr()?, copy.local_addr()?, socket))
        };
        let (theirs, ours, socket) = read().map_err(|error: std::io::Error| {
            Why(format!("the connection can't be read: {error}"))
        })?;
        Self::between(theirs, ours, socket)
    }

    /// Not on this system.
    #[cfg(not(unix))]
    pub fn accepted<T>(_: &T) -> Result<Self, Why> {
        Err(Why("this system is not asked who has a connection".into()))
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    fn between(theirs: SocketAddr, ours: SocketAddr, our_socket: u64) -> Result<Self, Why> {
        match (theirs, ours) {
            (SocketAddr::V4(theirs), SocketAddr::V4(ours))
                if theirs.ip().is_loopback() && ours.ip().is_loopback() =>
            {
                Ok(Self {
                    theirs,
                    ours,
                    our_socket,
                })
            }
            _ => Err(Why("it is not a connection over 127.0.0.1".into())),
        }
    }
}

/// When a process started, only for comparing.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Started(String);

impl Started {
    /// Whether a program that wrote down `text` for a process's start means
    /// this one: on Linux the clock ticks since the computer's start
    /// (`/proc/<pid>/stat`), on macOS the second in UTC, as in
    /// `Thu Dec 24 21:37:52 2026`.
    pub fn is_said_as(&self, text: &str) -> bool {
        system::said(self).is_some_and(|said| said.split_whitespace().eq(text.split_whitespace()))
    }
}

/// One process, and no later one with the same number.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Process {
    pub pid: u32,
    pub started: Started,
}

impl fmt::Display for Process {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "process {}", self.pid)
    }
}

impl Process {
    /// The process that has the number `pid` now.
    pub fn now(pid: u32) -> Option<Self> {
        system::started(pid).map(|started| Self { pid, started })
    }

    pub fn is_running(&self) -> bool {
        system::started(self.pid).as_ref() == Some(&self.started)
    }

    /// This process and all that descend from it, as they are now. Empty when it
    /// is gone.
    pub fn family(&self) -> Vec<Self> {
        let parents = system::parents();
        let mut family = vec![self.clone()];
        let mut at = 0;
        while let Some(parent) = family.get(at).map(|process| process.pid) {
            for (child, of) in &parents {
                if *of == parent
                    && !family.iter().any(|known| known.pid == *child)
                    && let Some(child) = Self::now(*child)
                {
                    family.push(child);
                }
            }
            at += 1;
        }
        // Asked last: its children were its own only if it still runs.
        if self.is_running() {
            family
        } else {
            Vec::new()
        }
    }

    /// Whether it runs the program in the file `program`, links followed. It says
    /// little by itself: anybody can start the same program.
    pub fn runs(&self, program: &Path) -> bool {
        system::runs(self.pid, program) && self.is_running()
    }
}

/// Why it can't be told, for a log line. It names no process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Why(String);

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Why {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// This one, and no other that can be seen.
    Yes(Process),
    /// Somebody else, or somebody else as well: all of them.
    No(Vec<Process>),
    /// It can't be told. Never a yes.
    Unknown(Why),
}

/// Whether `process` is the only one that has `connection`.
pub fn is_owned_by(connection: &Connection, process: &Process) -> Answer {
    is_owned_by_one_of(connection, std::slice::from_ref(process))
}

/// Whether exactly one process has `connection`, and it is one of `processes`.
pub fn is_owned_by_one_of(connection: &Connection, processes: &[Process]) -> Answer {
    answer(&System, connection, processes, SECOND_LOOK)
}

/// The processes that have `connection`.
pub fn owners(connection: &Connection) -> Result<Vec<Process>, Why> {
    look(&System, connection, None, SECOND_LOOK)
}

/// What the answers are made of. The tests bring their own.
trait Source {
    /// The processes that have the connection open, looked up in the network of
    /// the process `network`, or in this one's own.
    fn holders(&self, connection: &Connection, network: Option<u32>) -> Result<Vec<u32>, Why>;
    fn started(&self, pid: u32) -> Option<Started>;
}

struct System;

impl Source for System {
    fn holders(&self, connection: &Connection, network: Option<u32>) -> Result<Vec<u32>, Why> {
        system::holders(connection, network)
    }
    fn started(&self, pid: u32) -> Option<Started> {
        system::started(pid)
    }
}

fn answer(
    source: &impl Source,
    connection: &Connection,
    processes: &[Process],
    within: Duration,
) -> Answer {
    // One that runs, whose network the connection is looked up in. Without one
    // the owner can still be named.
    let running = processes
        .iter()
        .find(|process| source.started(process.pid).as_ref() == Some(&process.started));
    let network = running.map(|process| process.pid);
    match look(source, connection, network, within) {
        Err(why) => Answer::Unknown(why),
        Ok(mut owners) => match owners.pop() {
            Some(owner) if owners.is_empty() && processes.contains(&owner) => Answer::Yes(owner),
            last => {
                owners.extend(last);
                Answer::No(owners)
            }
        },
    }
}

/// The owners, asked again until there is one or `within` is over.
fn look(
    source: &impl Source,
    connection: &Connection,
    network: Option<u32>,
    within: Duration,
) -> Result<Vec<Process>, Why> {
    let end = Instant::now() + within;
    loop {
        let seen = look_once(source, connection, network);
        if matches!(&seen, Ok(owners) if owners.len() == 1) || Instant::now() >= end {
            return seen;
        }
        std::thread::sleep(PAUSE);
    }
}

/// Each owner's start is read before it is seen with the connection once more,
/// and after: so the process that started then has it, not a later one with its
/// number.
fn look_once(
    source: &impl Source,
    connection: &Connection,
    network: Option<u32>,
) -> Result<Vec<Process>, Why> {
    let changed = || Why("the connection changed hands while it was looked at".into());
    let read = |pids: &[u32]| -> Option<Vec<Process>> {
        let process = |pid: &u32| {
            source
                .started(*pid)
                .map(|started| Process { pid: *pid, started })
        };
        pids.iter().map(process).collect()
    };
    let pids = source.holders(connection, network)?;
    if pids.is_empty() {
        return Err(Why("no process that can be looked at has it".into()));
    }
    let before = read(&pids).ok_or_else(changed)?;
    let again = source.holders(connection, network)?;
    if again != pids || read(&again).as_ref() != Some(&before) {
        return Err(changed());
    }
    Ok(before)
}
