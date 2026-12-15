//! The only way across a routed worker's namespace: a socket pair the outer launcher makes and
//! the inner one inherits, with no path anything else could open.
//!
//! - Once, when the namespace is ready, the inner sends `READY` with `SCM_CREDENTIALS`. The
//!   outer has `SO_PASSCRED` on, so the kernel attaches the sender's credentials and translates
//!   its pid into the outer's view; nothing in the namespace can claim another pid.
//! - For each connection accepted inside, the inner sends the port's index and the connected
//!   socket itself with `SCM_RIGHTS`. The outer connects only the indexes it set up.
//!
//! `SOCK_SEQPACKET` keeps each message whole, with the descriptor it carries.

use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};

/// The first byte of the message that says the namespace is ready.
pub const READY: u8 = 0xff;

/// The most descriptors one message is read with; more are closed and the message refused.
const MAX_FDS: usize = 4;

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

/// A socket pair: the outer end, with `SO_PASSCRED` on, and the inner end. Both are
/// close-on-exec; the outer clears that on the inner end in the child it starts.
pub fn pair() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0 as RawFd; 2];
    // SAFETY: socketpair(2) writes two descriptors into `fds`, owned from here on.
    let (outer, inner) = unsafe {
        if libc::socketpair(
            libc::AF_UNIX,
            libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
            0,
            fds.as_mut_ptr(),
        ) != 0
        {
            return Err(last_error());
        }
        (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1]))
    };
    let on: libc::c_int = 1;
    // SAFETY: setsockopt(2) with an int option on a socket this owns.
    let set = unsafe {
        libc::setsockopt(
            outer.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PASSCRED,
            (&raw const on).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        )
    };
    if set != 0 {
        return Err(last_error());
    }
    Ok((outer, inner))
}

/// A control buffer, aligned for `cmsghdr`.
fn control(bytes: usize) -> Vec<u64> {
    vec![0u64; bytes.div_ceil(8)]
}

fn send(channel: BorrowedFd, byte: u8, kind: libc::c_int, payload: &[u8]) -> std::io::Result<()> {
    let mut data = [byte];
    let mut iov = libc::iovec {
        iov_base: data.as_mut_ptr().cast(),
        iov_len: 1,
    };
    // SAFETY: CMSG_SPACE is arithmetic.
    let space = unsafe { libc::CMSG_SPACE(payload.len() as u32) } as usize;
    let mut buffer = control(space);
    // SAFETY: `msg` points at `iov` and `buffer`, which outlive the call; the header and its
    // data are written inside `buffer`, sized by CMSG_SPACE for `payload`.
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &raw mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = buffer.as_mut_ptr().cast();
        msg.msg_controllen = space as _;
        let header = libc::CMSG_FIRSTHDR(&raw const msg);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = kind;
        (*header).cmsg_len = libc::CMSG_LEN(payload.len() as u32) as _;
        std::ptr::copy_nonoverlapping(payload.as_ptr(), libc::CMSG_DATA(header), payload.len());
        loop {
            let sent = libc::sendmsg(
                channel.as_raw_fd(),
                &raw const msg,
                libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT,
            );
            if sent >= 0 {
                return Ok(());
            }
            let error = last_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

/// Says the namespace is ready, with this process's credentials.
pub fn send_ready(channel: BorrowedFd) -> std::io::Result<()> {
    // SAFETY: getpid(2), getuid(2) and getgid(2) cannot fail.
    let credentials = unsafe {
        libc::ucred {
            pid: libc::getpid(),
            uid: libc::getuid(),
            gid: libc::getgid(),
        }
    };
    // SAFETY: `ucred` is plain data; its bytes are what SCM_CREDENTIALS carries.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            (&raw const credentials).cast::<u8>(),
            size_of::<libc::ucred>(),
        )
    };
    send(channel, READY, libc::SCM_CREDENTIALS, bytes)
}

/// Passes a connection accepted on the port at `index` across.
pub fn send_connection(
    channel: BorrowedFd,
    index: u8,
    connection: BorrowedFd,
) -> std::io::Result<()> {
    send(
        channel,
        index,
        libc::SCM_RIGHTS,
        &connection.as_raw_fd().to_ne_bytes(),
    )
}

/// What came across.
pub enum Message {
    /// The namespace is ready; `pid` is the inner launcher as the outer sees it.
    Ready { pid: libc::pid_t, uid: libc::uid_t },
    /// A connection accepted on the port at `index`.
    Connection { index: u8, socket: OwnedFd },
    /// The inner end is closed.
    Closed,
    /// A message without what it must carry; dropped.
    Malformed,
}

/// Waits for the next message.
pub fn receive(channel: BorrowedFd) -> std::io::Result<Message> {
    let mut data = [0u8; 1];
    let mut iov = libc::iovec {
        iov_base: data.as_mut_ptr().cast(),
        iov_len: 1,
    };
    // SAFETY: CMSG_SPACE is arithmetic.
    let space = unsafe {
        libc::CMSG_SPACE(size_of::<libc::ucred>() as u32)
            + libc::CMSG_SPACE((MAX_FDS * size_of::<RawFd>()) as u32)
    } as usize;
    let mut buffer = control(space);
    // SAFETY: `msg` points at `iov` and `buffer`, which outlive the call. The kernel writes
    // whole control messages inside `buffer`; each is read within its `cmsg_len`, and each
    // descriptor it carries is owned from here on (MSG_CMSG_CLOEXEC sets close-on-exec).
    unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &raw mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = buffer.as_mut_ptr().cast();
        msg.msg_controllen = space as _;
        let read = loop {
            let read = libc::recvmsg(channel.as_raw_fd(), &raw mut msg, libc::MSG_CMSG_CLOEXEC);
            if read >= 0 {
                break read;
            }
            let error = last_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(error);
            }
        };
        let mut sockets = Vec::new();
        let mut credentials = None;
        let mut header = libc::CMSG_FIRSTHDR(&raw const msg);
        while !header.is_null() {
            let len = (*header).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
            let body = libc::CMSG_DATA(header);
            match ((*header).cmsg_level, (*header).cmsg_type) {
                (libc::SOL_SOCKET, libc::SCM_RIGHTS) => {
                    for at in 0..len / size_of::<RawFd>() {
                        let fd = std::ptr::read_unaligned(body.cast::<RawFd>().add(at));
                        sockets.push(OwnedFd::from_raw_fd(fd));
                    }
                }
                (libc::SOL_SOCKET, libc::SCM_CREDENTIALS) if len >= size_of::<libc::ucred>() => {
                    credentials = Some(std::ptr::read_unaligned(body.cast::<libc::ucred>()));
                }
                _ => {}
            }
            header = libc::CMSG_NXTHDR(&raw const msg, header);
        }
        if read == 0 && sockets.is_empty() {
            return Ok(Message::Closed);
        }
        if msg.msg_flags & (libc::MSG_CTRUNC | libc::MSG_TRUNC) != 0 {
            return Ok(Message::Malformed);
        }
        Ok(match (data[0], credentials, sockets.len()) {
            (READY, Some(c), 0) => Message::Ready {
                pid: c.pid,
                uid: c.uid,
            },
            (READY, _, _) => Message::Malformed,
            (index, _, 1) => Message::Connection {
                index,
                socket: sockets.pop().expect("one"),
            },
            _ => Message::Malformed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::fd::AsFd;

    #[test]
    fn a_connection_and_the_senders_pid_cross() {
        let (outer, inner) = pair().unwrap();
        send_ready(inner.as_fd()).unwrap();
        let Message::Ready { pid, uid } = receive(outer.as_fd()).unwrap() else {
            panic!("ready first");
        };
        assert_eq!(pid, std::process::id() as i32);
        // SAFETY: getuid(2) cannot fail.
        assert_eq!(uid, unsafe { libc::getuid() });

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (accepted, _) = listener.accept().unwrap();
        send_connection(inner.as_fd(), 2, accepted.as_fd()).unwrap();
        drop(accepted);
        let Message::Connection { index, socket } = receive(outer.as_fd()).unwrap() else {
            panic!("a connection");
        };
        assert_eq!(index, 2);
        let mut passed = std::net::TcpStream::from(socket);
        passed.write_all(b"across").unwrap();
        let mut seen = [0u8; 6];
        client.read_exact(&mut seen).unwrap();
        assert_eq!(&seen, b"across");

        drop(inner);
        assert!(matches!(receive(outer.as_fd()).unwrap(), Message::Closed));
    }
}
