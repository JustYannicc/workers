//! `libproc`: each process's open files, and what the system says of the sockets
//! among them. Without root it answers for processes of the same user.

use std::ffi::{OsStr, c_int, c_void};
use std::fs;
use std::mem::{offset_of, size_of};
use std::net::SocketAddrV4;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

use crate::{Connection, Started, Why};

// <sys/proc_info.h>, where the libc crate has none of it.
const PROC_PIDFDSOCKETINFO: c_int = 3;
const SOCKINFO_TCP: c_int = 2;
const INI_IPV4: u8 = 1;
const TSI_S_ESTABLISHED: c_int = 4;

/// `struct in_sockinfo`. An address over IPv4 is the last of its four words.
#[repr(C)]
struct InSockInfo {
    foreign_port: c_int,
    local_port: c_int,
    generation: u64,
    flags: u32,
    flow: u32,
    version: u8,
    ttl: u8,
    reserved: u32,
    foreign_address: [u32; 4],
    local_address: [u32; 4],
    v4: u8,
    v6: [u32; 3],
}

/// `struct tcp_sockinfo`.
#[repr(C)]
struct TcpSockInfo {
    ini: InSockInfo,
    state: c_int,
    timer: [c_int; 4],
    segment: c_int,
    flags: u32,
    reserved: u32,
    handle: u64,
}

/// `struct socket_fdinfo`, as far as it is the same for every kind of socket,
/// then the part of a TCP one, then room for the largest kind.
#[repr(C)]
struct SocketFdInfo {
    /// `struct proc_fileinfo`, and of `struct socket_info` all before its kind.
    before: [u64; 32],
    kind: c_int,
    reserved: u32,
    tcp: TcpSockInfo,
    rest: [u64; 51],
}

// As the C compiler lays them out (macOS SDK 27).
const _: () = {
    assert!(size_of::<InSockInfo>() == 80);
    assert!(size_of::<TcpSockInfo>() == 120);
    assert!(size_of::<SocketFdInfo>() == 792);
    assert!(offset_of!(SocketFdInfo, kind) == 256);
    assert!(offset_of!(SocketFdInfo, tcp.ini.foreign_port) == 264);
    assert!(offset_of!(SocketFdInfo, tcp.ini.version) == 288);
    assert!(offset_of!(SocketFdInfo, tcp.ini.foreign_address) == 296);
    assert!(offset_of!(SocketFdInfo, tcp.ini.local_address) == 312);
    assert!(offset_of!(SocketFdInfo, tcp.state) == 344);
};

pub(crate) fn holders(connection: &Connection, _network: Option<u32>) -> Result<Vec<u32>, Why> {
    let mut holders: Vec<u32> = pids()
        .into_iter()
        .filter(|pid| sockets(*pid).any(|fd| is_their_end(*pid, fd, connection)))
        .collect();
    holders.sort_unstable();
    Ok(holders)
}

fn is_their_end(pid: u32, fd: c_int, connection: &Connection) -> bool {
    // SAFETY: plain numbers, for which all zeros is a value, and the size given
    // is that of the buffer.
    let mut info: SocketFdInfo = unsafe { std::mem::zeroed() };
    let size = size_of::<SocketFdInfo>() as c_int;
    let read = unsafe {
        libc::proc_pidfdinfo(
            pid as c_int,
            fd,
            PROC_PIDFDSOCKETINFO,
            (&raw mut info).cast::<c_void>(),
            size,
        )
    };
    let ini = &info.tcp.ini;
    read == size
        && info.kind == SOCKINFO_TCP
        && info.tcp.state == TSI_S_ESTABLISHED
        && ini.version == INI_IPV4
        && address(ini.local_address, ini.local_port) == connection.theirs
        && address(ini.foreign_address, ini.foreign_port) == connection.ours
}

/// Both in network order, the port in the first two bytes of its word.
fn address(words: [u32; 4], port: c_int) -> SocketAddrV4 {
    let port = port.to_ne_bytes();
    SocketAddrV4::new(
        words[3].to_ne_bytes().into(),
        u16::from_be_bytes([port[0], port[1]]),
    )
}

/// Asks for a list whose length may change until it fits with room to spare.
fn list<T: Copy + Default>(ask: impl Fn(*mut c_void, c_int) -> c_int) -> Vec<T> {
    let item = size_of::<T>();
    let mut room = usize::try_from(ask(std::ptr::null_mut(), 0)).unwrap_or(0) / item + 32;
    for _ in 0..8 {
        let mut items = vec![T::default(); room];
        let read = ask(items.as_mut_ptr().cast(), (room * item) as c_int);
        let read = usize::try_from(read).unwrap_or(0) / item;
        if read < room {
            items.truncate(read);
            return items;
        }
        room *= 2;
    }
    Vec::new()
}

fn pids() -> Vec<u32> {
    // SAFETY: the size given is that of the buffer, and with none it only counts.
    // It answers with a number of processes, not of bytes.
    let pids = list::<c_int>(|buffer, size| {
        unsafe { libc::proc_listallpids(buffer, size) }.saturating_mul(size_of::<c_int>() as c_int)
    });
    let pids = pids.into_iter().filter_map(|pid| u32::try_from(pid).ok());
    pids.filter(|pid| *pid != 0).collect()
}

fn sockets(pid: u32) -> impl Iterator<Item = c_int> {
    // SAFETY: as above. `(number, kind)` is laid out as `proc_fdinfo` is.
    let files = list::<[i32; 2]>(|buffer, size| unsafe {
        libc::proc_pidinfo(pid as c_int, libc::PROC_PIDLISTFDS, 0, buffer, size)
    });
    files
        .into_iter()
        .filter_map(|[fd, kind]| (kind == libc::PROX_FDTYPE_SOCKET).then_some(fd))
}

fn about(pid: u32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: plain numbers and texts, for which all zeros is a value, and the
    // size given is that of the buffer.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as c_int;
    let read = unsafe {
        libc::proc_pidinfo(
            pid as c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    (read == size).then_some(info)
}

pub(crate) fn started(pid: u32) -> Option<Started> {
    let info = about(pid)?;
    let (second, rest) = (info.pbi_start_tvsec, info.pbi_start_tvusec);
    (second != 0).then(|| Started(format!("{second}.{rest:06}")))
}

/// As `ps -o lstart` shows it in UTC.
pub(crate) fn said(started: &Started) -> Option<String> {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds: u64 = started.0.split_once('.')?.0.parse().ok()?;
    let (days, second) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = date(days);
    Some(format!(
        "{} {} {day} {:02}:{:02}:{:02} {year}",
        DAYS[(days % 7) as usize],
        MONTHS[month],
        second / 3_600,
        second / 60 % 60,
        second % 60
    ))
}

/// The year, the month from 0 and the day of the month, `days` after 1970 began.
fn date(mut days: u64) -> (u64, usize, u64) {
    let mut year = 1970;
    loop {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let lengths = [
            31,
            28 + u64::from(leap),
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        for (month, length) in lengths.into_iter().enumerate() {
            if days < length {
                return (year, month, days + 1);
            }
            days -= length;
        }
        year += 1;
    }
}

/// Each process with its parent.
pub(crate) fn parents() -> Vec<(u32, u32)> {
    pids()
        .into_iter()
        .filter_map(|pid| Some((pid, about(pid)?.pbi_ppid)))
        .collect()
}

pub(crate) fn runs(pid: u32, program: &Path) -> bool {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the size given is that of the buffer.
    let length =
        unsafe { libc::proc_pidpath(pid as c_int, path.as_mut_ptr().cast(), path.len() as u32) };
    let Some(running) = usize::try_from(length).ok().and_then(|end| path.get(..end)) else {
        return false;
    };
    let file = |path: &Path| fs::metadata(path).ok().map(|file| (file.dev(), file.ino()));
    let running = file(Path::new(OsStr::from_bytes(running)));
    running.is_some() && running == file(program)
}
