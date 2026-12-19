//! Descriptors passed over Unix sockets: the hand-off to a [`crate::Target::Fd`], and the
//! messages beneath it and beneath the launchers' own channel ([`crate::channel`]).

use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};

/// The most descriptors one message is read with; more are closed and the message dropped.
const MAX_FDS: usize = 4;

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

/// A control buffer, aligned for `cmsghdr`.
fn control(bytes: usize) -> Vec<u64> {
    vec![0u64; bytes.div_ceil(8)]
}

/// How long a message waits for room on a full socket before it is given up: a burst the
/// reader has not caught up with is held, not dropped, while a reader that stopped reading does
/// not hold the rest up for ever.
pub const HANDOFF_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Waits up to `left` for room to send on `to`; whether there is.
fn room(to: RawFd, left: std::time::Duration) -> bool {
    let mut poll = libc::pollfd {
        fd: to,
        events: libc::POLLOUT,
        revents: 0,
    };
    let ms = libc::c_int::try_from(left.as_millis()).unwrap_or(libc::c_int::MAX);
    // SAFETY: poll(2) on one descriptor number.
    unsafe { libc::poll(&raw mut poll, 1, ms.max(1)) > 0 }
}

#[cfg(target_os = "linux")]
const SEND_FLAGS: libc::c_int = libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT;
#[cfg(not(target_os = "linux"))]
const SEND_FLAGS: libc::c_int = libc::MSG_DONTWAIT;

/// Sends `data`, with one control message of `kind` carrying `payload` when `cmsg` is given. A
/// full socket is waited on for up to `wait` (none with [`std::time::Duration::ZERO`]), then
/// `WouldBlock`.
fn send_raw(
    to: RawFd,
    data: &[u8],
    cmsg: Option<(libc::c_int, &[u8])>,
    wait: std::time::Duration,
) -> std::io::Result<()> {
    let deadline = std::time::Instant::now() + wait;
    let mut iov = libc::iovec {
        iov_base: data.as_ptr().cast_mut().cast(),
        iov_len: data.len(),
    };
    let payload_len = cmsg.map_or(0, |(_, payload)| payload.len());
    // SAFETY: CMSG_SPACE is arithmetic.
    let space = unsafe { libc::CMSG_SPACE(payload_len as u32) } as usize;
    let mut buffer = control(space);
    // SAFETY: `msg` points at `iov` and `buffer`, which outlive the call; the kernel only reads
    // `data` through `iov`. The header and its data are written inside `buffer`, sized by
    // CMSG_SPACE for the payload.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &raw mut iov;
        msg.msg_iovlen = 1;
        if let Some((kind, payload)) = cmsg {
            msg.msg_control = buffer.as_mut_ptr().cast();
            msg.msg_controllen = space as _;
            let header = libc::CMSG_FIRSTHDR(&raw const msg);
            (*header).cmsg_level = libc::SOL_SOCKET;
            (*header).cmsg_type = kind;
            (*header).cmsg_len = libc::CMSG_LEN(payload.len() as u32) as _;
            std::ptr::copy_nonoverlapping(payload.as_ptr(), libc::CMSG_DATA(header), payload.len());
        }
        loop {
            let sent = libc::sendmsg(to, &raw const msg, SEND_FLAGS);
            if sent >= 0 {
                return Ok(());
            }
            let error = last_error();
            match error.kind() {
                std::io::ErrorKind::Interrupted => {}
                std::io::ErrorKind::WouldBlock => {
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() || !room(to, left) {
                        return Err(error);
                    }
                }
                _ => return Err(error),
            }
        }
    }
}

/// Sends `data` with one control message of `kind` carrying `payload`, waiting up to `wait`
/// for room.
#[cfg(target_os = "linux")]
pub(crate) fn send_message(
    to: BorrowedFd,
    data: &[u8],
    kind: libc::c_int,
    payload: &[u8],
    wait: std::time::Duration,
) -> std::io::Result<()> {
    send_raw(to.as_raw_fd(), data, Some((kind, payload)), wait)
}

/// Sends `data` alone, waiting up to [`HANDOFF_WAIT`] for room.
pub(crate) fn send_plain(to: RawFd, data: &[u8]) -> std::io::Result<()> {
    send_raw(to, data, None, HANDOFF_WAIT)
}

/// Sends `data` with the descriptor `fd` in `SCM_RIGHTS`, waiting up to [`HANDOFF_WAIT`] for
/// room.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn send_with_fd(to: BorrowedFd, data: &[u8], fd: RawFd) -> std::io::Result<()> {
    send_raw(
        to.as_raw_fd(),
        data,
        Some((libc::SCM_RIGHTS, &fd.to_ne_bytes())),
        HANDOFF_WAIT,
    )
}

/// What one message carried.
pub(crate) struct Received {
    /// Bytes read; 0 with no descriptor is the other end closed.
    pub len: usize,
    pub fds: Vec<OwnedFd>,
    /// The sender's pid and uid, as this process sees them (Linux, with `SO_PASSCRED` on).
    #[cfg(target_os = "linux")]
    pub credentials: Option<libc::ucred>,
    /// The data or the control messages did not fit.
    pub truncated: bool,
}

/// Waits for the next message into `data`. Every descriptor it carries is owned from here on,
/// close-on-exec.
pub(crate) fn receive_message(from: BorrowedFd, data: &mut [u8]) -> std::io::Result<Received> {
    receive_with(from, data, 0)
}

/// The next message into `data` if one is there now, else `WouldBlock`.
#[cfg(target_os = "linux")]
pub(crate) fn receive_now(from: BorrowedFd, data: &mut [u8]) -> std::io::Result<Received> {
    receive_with(from, data, libc::MSG_DONTWAIT)
}

/// Sends `data` alone if there is room now, else `WouldBlock`.
#[cfg(target_os = "linux")]
pub(crate) fn send_now(to: RawFd, data: &[u8]) -> std::io::Result<()> {
    send_raw(to, data, None, std::time::Duration::ZERO)
}

fn receive_with(
    from: BorrowedFd,
    data: &mut [u8],
    extra: libc::c_int,
) -> std::io::Result<Received> {
    let mut iov = libc::iovec {
        iov_base: data.as_mut_ptr().cast(),
        iov_len: data.len(),
    };
    // SAFETY: CMSG_SPACE is arithmetic.
    #[cfg(target_os = "linux")]
    let space = unsafe {
        libc::CMSG_SPACE(size_of::<libc::ucred>() as u32)
            + libc::CMSG_SPACE((MAX_FDS * size_of::<RawFd>()) as u32)
    } as usize;
    // SAFETY: CMSG_SPACE is arithmetic.
    #[cfg(not(target_os = "linux"))]
    let space = unsafe { libc::CMSG_SPACE((MAX_FDS * size_of::<RawFd>()) as u32) } as usize;
    let mut buffer = control(space);
    // Where the platform has it, every descriptor arrives close-on-exec. Where it does not
    // (macOS), each is made so just after: a thread of this process that forks and execs in
    // between can hand it to that program.
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "illumos",
    ))]
    let flags = libc::MSG_CMSG_CLOEXEC;
    #[cfg(not(any(
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "illumos",
    )))]
    let flags = 0;
    // SAFETY: `msg` points at `iov` and `buffer`, which outlive the call. The kernel writes
    // whole control messages inside `buffer`; each is read within its `cmsg_len`, and each
    // descriptor it carries is owned from here on.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &raw mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = buffer.as_mut_ptr().cast();
        msg.msg_controllen = space as _;
        let read = loop {
            let read = libc::recvmsg(from.as_raw_fd(), &raw mut msg, flags | extra);
            if read >= 0 {
                break read as usize;
            }
            let error = last_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(error);
            }
        };
        let mut received = Received {
            len: read,
            fds: Vec::new(),
            #[cfg(target_os = "linux")]
            credentials: None,
            truncated: msg.msg_flags & (libc::MSG_CTRUNC | libc::MSG_TRUNC) != 0,
        };
        let mut header = libc::CMSG_FIRSTHDR(&raw const msg);
        while !header.is_null() {
            let len = (*header).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
            let body = libc::CMSG_DATA(header);
            match ((*header).cmsg_level, (*header).cmsg_type) {
                (libc::SOL_SOCKET, libc::SCM_RIGHTS) => {
                    for at in 0..len / size_of::<RawFd>() {
                        let fd = std::ptr::read_unaligned(body.cast::<RawFd>().add(at));
                        received.fds.push(OwnedFd::from_raw_fd(fd));
                    }
                }
                #[cfg(target_os = "linux")]
                (libc::SOL_SOCKET, libc::SCM_CREDENTIALS) if len >= size_of::<libc::ucred>() => {
                    received.credentials =
                        Some(std::ptr::read_unaligned(body.cast::<libc::ucred>()));
                }
                _ => {}
            }
            header = libc::CMSG_NXTHDR(&raw const msg, header);
        }
        if flags == 0 {
            for fd in &received.fds {
                libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
            }
        }
        Ok(received)
    }
}

/// A socket pair for [`crate::Target::Fd`]: give the first end's number as the target, read
/// connections from the second with [`receive_connection`]. Both are close-on-exec (on macOS,
/// which cannot make them so at once, just after they are made, as [`receive_connection`]'s
/// descriptors are). Each message stays whole (`SOCK_SEQPACKET` on Linux, `SOCK_DGRAM`
/// elsewhere).
pub fn handoff_pair() -> std::io::Result<(OwnedFd, OwnedFd)> {
    #[cfg(target_os = "linux")]
    let kind = libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC;
    #[cfg(not(target_os = "linux"))]
    let kind = libc::SOCK_DGRAM;
    let mut fds = [0 as RawFd; 2];
    // SAFETY: socketpair(2) writes two descriptors into `fds`, owned from here on; fcntl(2) on
    // them.
    unsafe {
        if libc::socketpair(libc::AF_UNIX, kind, 0, fds.as_mut_ptr()) != 0 {
            return Err(last_error());
        }
        let pair = (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1]));
        #[cfg(not(target_os = "linux"))]
        for fd in fds {
            if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) != 0 {
                return Err(last_error());
            }
        }
        Ok(pair)
    }
}

/// Hands `connection`, accepted on `port` inside, to the [`crate::Target::Fd`] socket `to`.
#[cfg(target_os = "linux")]
pub(crate) fn send_connection(
    to: BorrowedFd,
    port: u16,
    connection: BorrowedFd,
) -> std::io::Result<()> {
    send_with_fd(to, &port.to_be_bytes(), connection.as_raw_fd())
}

/// Waits for the next connection handed over `from` (the second end of [`handoff_pair`], or a
/// socket whose other end is a [`crate::Target::Fd`]): the port it was accepted on inside, and
/// the connected socket, close-on-exec (see [`handoff_pair`] for macOS). `None` once the other
/// end is closed. A message that is not one port and one descriptor is dropped, with what it
/// carried: a caller of dynamic forwards reads with [`crate::receive_handoff`] instead, since
/// this skips their replies.
pub fn receive_connection(from: BorrowedFd) -> std::io::Result<Option<(u16, OwnedFd)>> {
    loop {
        let mut data = [0u8; 2];
        let mut received = receive_message(from, &mut data)?;
        if received.len == 0 && received.fds.is_empty() {
            return Ok(None);
        }
        if received.len == 2 && received.fds.len() == 1 && !received.truncated {
            let socket = received.fds.pop().expect("one");
            return Ok(Some((u16::from_be_bytes(data), socket)));
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::fd::AsFd;

    #[test]
    fn a_connection_handed_over_keeps_its_port_and_its_bytes() {
        let (target, from) = handoff_pair().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (accepted, _) = listener.accept().unwrap();
        send_connection(target.as_fd(), 8080, accepted.as_fd()).unwrap();
        drop(accepted);
        let (port, socket) = receive_connection(from.as_fd()).unwrap().unwrap();
        assert_eq!(port, 8080);
        let mut passed = std::net::TcpStream::from(socket);
        passed.write_all(b"across").unwrap();
        let mut seen = [0u8; 6];
        client.read_exact(&mut seen).unwrap();
        assert_eq!(&seen, b"across");
        drop(target);
        assert!(receive_connection(from.as_fd()).unwrap().is_none());
    }
}
