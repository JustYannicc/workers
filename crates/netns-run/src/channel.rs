//! The only way across the namespace: a socket pair the outer launcher makes and the inner one
//! inherits, with no path anything else could open.
//!
//! - Once, when the namespace is ready, the inner sends [`READY`] with `SCM_CREDENTIALS`. The
//!   outer has `SO_PASSCRED` on, so the kernel attaches the sender's credentials and translates
//!   its pid into the outer's view; nothing in the namespace can claim another pid.
//! - When a step fails before that, the inner sends [`FAILED`] and why, and exits.
//! - For each connection accepted inside, the inner sends the forward's index and the connected
//!   socket itself with `SCM_RIGHTS`. The outer serves only the indexes it set up.
//! - For a dynamic forward ([`crate::dynamic`]) the outer sends [`CONTROL`]: add or remove a
//!   port at an index it chose; the inner does it and sends [`ANSWER`] with the status, after
//!   every connection of that index it accepted before a remove, and before any of an add.
//!
//! `SOCK_SEQPACKET` keeps each message whole, with the descriptor it carries.

use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};

use crate::handoff::{HANDOFF_WAIT, receive_message, send_message, send_plain};

/// The first byte of the message that says the namespace is ready.
pub const READY: u8 = 0xff;
/// The first byte of the message that says a step failed; the rest is why, in UTF-8.
pub const FAILED: u8 = 0xfe;

/// The outer's answer to [`READY`] once it has checked the namespace for itself: the inner
/// starts the child only after it.
pub const GO: u8 = 0xfb;

/// Lets the inner start the child.
pub fn send_go(channel: BorrowedFd) -> std::io::Result<()> {
    send_plain(channel.as_raw_fd(), &[GO])
}

/// Waits for [`GO`]; an error once the outer's end is closed without it.
pub fn wait_go(channel: BorrowedFd) -> std::io::Result<()> {
    loop {
        let mut data = [0u8; 8];
        let received = receive_message(channel, &mut data)?;
        if received.len == 0 && received.fds.is_empty() {
            return Err(std::io::Error::other("the outer launcher is gone"));
        }
        if received.len == 1 && data[0] == GO && received.fds.is_empty() {
            return Ok(());
        }
    }
}

/// The first byte of a message from the outer: `op` (1 add, 2 remove), the forward's index,
/// the port (big-endian).
pub const CONTROL: u8 = 0xfc;
/// The first byte of the inner's answer to a [`CONTROL`]: `op`, index, port, status (the
/// status byte of [`crate::dynamic`]).
pub const ANSWER: u8 = 0xfd;

/// A [`CONTROL`] or [`ANSWER`] about the forward at `index`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub op: u8,
    pub index: u8,
    pub port: u16,
}

/// Asks the inner to add or remove a forward.
pub fn send_control(channel: BorrowedFd, control: Control) -> std::io::Result<()> {
    let [high, low] = control.port.to_be_bytes();
    send_plain(
        channel.as_raw_fd(),
        &[CONTROL, control.op, control.index, high, low],
    )
}

/// The inner's answer, as sent.
pub fn answer_frame(control: Control, status: u8) -> [u8; 6] {
    let [high, low] = control.port.to_be_bytes();
    [ANSWER, control.op, control.index, high, low, status]
}

/// The [`CONTROL`] in `data`, read by the inner; `None` for anything else.
pub fn decode_control(data: &[u8]) -> Option<Control> {
    match data {
        [CONTROL, op, index, high, low] => Some(Control {
            op: *op,
            index: *index,
            port: u16::from_be_bytes([*high, *low]),
        }),
        _ => None,
    }
}

/// The longest reason a [`FAILED`] message carries.
const REASON_MAX: usize = 2048;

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

/// This process's credentials, as the bytes `SCM_CREDENTIALS` carries.
fn own_credentials() -> Vec<u8> {
    // SAFETY: getpid(2), getuid(2) and getgid(2) cannot fail.
    let credentials = unsafe {
        libc::ucred {
            pid: libc::getpid(),
            uid: libc::getuid(),
            gid: libc::getgid(),
        }
    };
    // SAFETY: `ucred` is plain data; its bytes are what SCM_CREDENTIALS carries.
    unsafe {
        std::slice::from_raw_parts(
            (&raw const credentials).cast::<u8>(),
            size_of::<libc::ucred>(),
        )
    }
    .to_vec()
}

/// Says the namespace is ready, with this process's credentials.
pub fn send_ready(channel: BorrowedFd) -> std::io::Result<()> {
    send_message(
        channel,
        &[READY],
        libc::SCM_CREDENTIALS,
        &own_credentials(),
        HANDOFF_WAIT,
    )
}

/// Says a step failed, and why, with this process's credentials.
pub fn send_failed(channel: BorrowedFd, reason: &str) -> std::io::Result<()> {
    let mut end = reason.len().min(REASON_MAX);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    let mut data = vec![FAILED];
    data.extend_from_slice(&reason.as_bytes()[..end]);
    send_message(
        channel,
        &data,
        libc::SCM_CREDENTIALS,
        &own_credentials(),
        HANDOFF_WAIT,
    )
}

/// Passes a connection accepted for the forward at `index` across, without waiting: a full
/// channel is `WouldBlock`, which the inner launcher waits out without blocking its loop.
pub fn send_connection(
    channel: BorrowedFd,
    index: u8,
    connection: BorrowedFd,
) -> std::io::Result<()> {
    send_message(
        channel,
        &[index],
        libc::SCM_RIGHTS,
        &connection.as_raw_fd().to_ne_bytes(),
        std::time::Duration::ZERO,
    )
}

/// What came across.
pub enum Message {
    /// The namespace is ready; `pid` is the inner launcher as the outer sees it.
    Ready { pid: libc::pid_t, uid: libc::uid_t },
    /// A step inside failed, for this reason.
    Failed(String),
    /// A connection accepted for the forward at `index`.
    Connection { index: u8, socket: OwnedFd },
    /// The inner's answer to a [`CONTROL`].
    Answer { control: Control, status: u8 },
    /// The inner end is closed.
    Closed,
    /// A message without what it must carry; dropped.
    Malformed,
}

/// Waits for the next message.
pub fn receive(channel: BorrowedFd) -> std::io::Result<Message> {
    let mut data = vec![0u8; 1 + REASON_MAX];
    let mut received = receive_message(channel, &mut data)?;
    if received.len == 0 && received.fds.is_empty() {
        return Ok(Message::Closed);
    }
    if received.truncated || received.len == 0 {
        return Ok(Message::Malformed);
    }
    Ok(
        match (
            data[0],
            received.credentials,
            received.fds.len(),
            received.len,
        ) {
            (READY, Some(c), 0, 1) => Message::Ready {
                pid: c.pid,
                uid: c.uid,
            },
            (FAILED, Some(_), 0, len) => {
                Message::Failed(String::from_utf8_lossy(&data[1..len]).into_owned())
            }
            (READY | FAILED, _, _, _) => Message::Malformed,
            (ANSWER, _, 0, 6) => Message::Answer {
                control: Control {
                    op: data[1],
                    index: data[2],
                    port: u16::from_be_bytes([data[3], data[4]]),
                },
                status: data[5],
            },
            (ANSWER | CONTROL, _, _, _) => Message::Malformed,
            (index, _, 1, 1) => Message::Connection {
                index,
                socket: received.fds.pop().expect("one"),
            },
            _ => Message::Malformed,
        },
    )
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

        send_failed(inner.as_fd(), "could not mask /x").unwrap();
        let Message::Failed(reason) = receive(outer.as_fd()).unwrap() else {
            panic!("a failure");
        };
        assert_eq!(reason, "could not mask /x");

        drop(inner);
        assert!(matches!(receive(outer.as_fd()).unwrap(), Message::Closed));
    }
}
