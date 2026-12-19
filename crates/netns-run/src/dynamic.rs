//! Dynamic forwards: loopback ports added to and removed from a running namespace, each handing
//! its connections to the spec's one [`crate::Target::Fd`] socket
//! ([`crate::NetnsSpec::dynamic_forwards`]). The caller asks over the same socket pair its
//! connections arrive on, and reads the answers among them.
//!
//! Frames, each one message of the `SOCK_SEQPACKET` pair ([`crate::handoff_pair`]):
//!
//! | Frame | Bytes | Layout |
//! | --- | --- | --- |
//! | Connection (to the caller) | 2, one descriptor | `inner_port: u16 BE`, the socket in `SCM_RIGHTS` |
//! | Request (from the caller) | 12 | `version: u8 = 1`, `op: u8` (1 add, 2 remove), `request_id: u64 BE`, `inner_port: u16 BE` |
//! | Reply (to the caller) | 13, no descriptor | `version: u8 = 1`, `op: u8 = 0x80`, `request_id: u64 BE`, `inner_port: u16 BE`, `status: u8` |
//!
//! Statuses: 0 Ok, 1 AlreadyExists, 2 InvalidPort, 3 Capacity, 4 SetupFailed ([`ForwardError`]).

use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};

use crate::handoff::{receive_message, send_plain};

/// The version byte every request and reply carries.
pub const PROTOCOL_VERSION: u8 = 1;
/// The request that adds a port.
pub const OP_ADD: u8 = 1;
/// The request that removes one.
pub const OP_REMOVE: u8 = 2;
/// A reply's op byte.
pub const OP_REPLY: u8 = 0x80;
/// A request's length.
pub const REQUEST_LEN: usize = 12;
/// A reply's length.
pub const REPLY_LEN: usize = 13;

/// Why a request was not done. The numbers are the reply's status byte, and do not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ForwardError {
    /// Add: the port is forwarded already, statically or dynamically; nothing was replaced.
    AlreadyExists = 1,
    /// Add or remove of port 0, or remove of a port the spec forwards statically.
    InvalidPort = 2,
    /// Add: static and dynamic forwards together are at [`crate::MAX_FORWARDS`].
    Capacity = 3,
    /// The namespace could not do it: the port cannot be listened on inside (the child holds
    /// it, say), or the launcher inside is gone.
    SetupFailed = 4,
}

impl std::fmt::Display for ForwardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AlreadyExists => "the port is forwarded already",
            Self::InvalidPort => "not a port that can be added or removed",
            Self::Capacity => "no room for another forward",
            Self::SetupFailed => "the namespace could not listen on it",
        })
    }
}

impl std::error::Error for ForwardError {}

/// The status byte for `result`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn status_byte(result: Result<(), ForwardError>) -> u8 {
    match result {
        Ok(()) => 0,
        Err(error) => error as u8,
    }
}

/// The result a status byte stands for; `None` for one this version does not know.
pub(crate) fn from_status(status: u8) -> Option<Result<(), ForwardError>> {
    Some(match status {
        0 => Ok(()),
        1 => Err(ForwardError::AlreadyExists),
        2 => Err(ForwardError::InvalidPort),
        3 => Err(ForwardError::Capacity),
        4 => Err(ForwardError::SetupFailed),
        _ => return None,
    })
}

/// What [`receive_handoff`] read.
#[derive(Debug)]
pub enum Handed {
    /// A connection accepted inside on `inner_port`; the socket is the caller's from here on.
    Connection { inner_port: u16, socket: OwnedFd },
    /// The answer to the request `request_id` about `inner_port`.
    Reply {
        request_id: u64,
        inner_port: u16,
        result: Result<(), ForwardError>,
    },
}

/// A request: add or remove `inner_port`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Request {
    pub op: u8,
    pub request_id: u64,
    pub inner_port: u16,
}

pub(crate) fn encode_request(request: Request) -> [u8; REQUEST_LEN] {
    let mut frame = [0u8; REQUEST_LEN];
    frame[0] = PROTOCOL_VERSION;
    frame[1] = request.op;
    frame[2..10].copy_from_slice(&request.request_id.to_be_bytes());
    frame[10..12].copy_from_slice(&request.inner_port.to_be_bytes());
    frame
}

/// A request read from `data`; `None` for anything else (another version or op, another
/// length), which is dropped without an answer.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn decode_request(data: &[u8]) -> Option<Request> {
    let frame: &[u8; REQUEST_LEN] = data.try_into().ok()?;
    if frame[0] != PROTOCOL_VERSION || !matches!(frame[1], OP_ADD | OP_REMOVE) {
        return None;
    }
    Some(Request {
        op: frame[1],
        request_id: u64::from_be_bytes(frame[2..10].try_into().ok()?),
        inner_port: u16::from_be_bytes([frame[10], frame[11]]),
    })
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn encode_reply(
    request_id: u64,
    inner_port: u16,
    result: Result<(), ForwardError>,
) -> [u8; REPLY_LEN] {
    let mut frame = [0u8; REPLY_LEN];
    frame[0] = PROTOCOL_VERSION;
    frame[1] = OP_REPLY;
    frame[2..10].copy_from_slice(&request_id.to_be_bytes());
    frame[10..12].copy_from_slice(&inner_port.to_be_bytes());
    frame[12] = status_byte(result);
    frame
}

fn decode_reply(data: &[u8]) -> Option<Handed> {
    let frame: &[u8; REPLY_LEN] = data.try_into().ok()?;
    if frame[0] != PROTOCOL_VERSION || frame[1] != OP_REPLY {
        return None;
    }
    Some(Handed::Reply {
        request_id: u64::from_be_bytes(frame[2..10].try_into().ok()?),
        inner_port: u16::from_be_bytes([frame[10], frame[11]]),
        result: from_status(frame[12])?,
    })
}

/// Asks the namespace to listen on `inner_port` and hand its connections over, like a static
/// forward. Only sends: the answer arrives through [`receive_handoff`], as a
/// [`Handed::Reply`] with this `request_id`, and no connection for the port comes before it.
/// `to` is the caller's end of the pair whose other end is the spec's
/// [`crate::NetnsSpec::dynamic_forwards`].
pub fn add_forward(to: BorrowedFd, request_id: u64, inner_port: u16) -> std::io::Result<()> {
    let frame = encode_request(Request {
        op: OP_ADD,
        request_id,
        inner_port,
    });
    send_plain(to.as_raw_fd(), &frame)
}

/// Asks the namespace to stop listening on `inner_port`. Only sends: every connection accepted
/// on it before the listener closed arrives before the [`Handed::Reply`] with this
/// `request_id`, and none after. Removing a port that is not forwarded is `Ok`.
pub fn remove_forward(to: BorrowedFd, request_id: u64, inner_port: u16) -> std::io::Result<()> {
    let frame = encode_request(Request {
        op: OP_REMOVE,
        request_id,
        inner_port,
    });
    send_plain(to.as_raw_fd(), &frame)
}

/// Waits for the next connection or reply on `from`, the caller's end of the pair. The caller
/// reads it from one place only, so nothing waiting for a reply swallows a connection. `None`
/// once the other end is closed. A message that is neither is dropped, with what it carried.
pub fn receive_handoff(from: BorrowedFd) -> std::io::Result<Option<Handed>> {
    loop {
        let mut data = [0u8; REPLY_LEN];
        let mut received = receive_message(from, &mut data)?;
        if received.len == 0 && received.fds.is_empty() {
            return Ok(None);
        }
        if received.truncated {
            continue;
        }
        match (received.len, received.fds.len()) {
            (2, 1) => {
                return Ok(Some(Handed::Connection {
                    inner_port: u16::from_be_bytes([data[0], data[1]]),
                    socket: received.fds.pop().expect("one"),
                }));
            }
            (REPLY_LEN, 0) => {
                if let Some(reply) = decode_reply(&data) {
                    return Ok(Some(reply));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::AsFd;

    #[test]
    fn a_request_and_a_reply_have_the_agreed_layout() {
        let frame = encode_request(Request {
            op: OP_ADD,
            request_id: 0x0102_0304_0506_0708,
            inner_port: 8080,
        });
        assert_eq!(frame, [1, 1, 1, 2, 3, 4, 5, 6, 7, 8, 0x1f, 0x90]);
        assert_eq!(
            decode_request(&frame),
            Some(Request {
                op: OP_ADD,
                request_id: 0x0102_0304_0506_0708,
                inner_port: 8080
            })
        );
        let reply = encode_reply(7, 9, Err(ForwardError::Capacity));
        assert_eq!(reply, [1, 0x80, 0, 0, 0, 0, 0, 0, 0, 7, 0, 9, 3]);
        for (status, result) in [
            (0, Ok(())),
            (1, Err(ForwardError::AlreadyExists)),
            (2, Err(ForwardError::InvalidPort)),
            (3, Err(ForwardError::Capacity)),
            (4, Err(ForwardError::SetupFailed)),
        ] {
            assert_eq!(status_byte(result), status);
            assert_eq!(from_status(status), Some(result));
        }
        assert_eq!(from_status(5), None);
        // Another version, another op, another length: no request.
        let mut other = frame;
        other[0] = 2;
        assert_eq!(decode_request(&other), None);
        other = frame;
        other[1] = 3;
        assert_eq!(decode_request(&other), None);
        assert_eq!(decode_request(&frame[..11]), None);
    }

    #[test]
    fn replies_and_connections_are_told_apart_and_receive_connection_skips_replies() {
        let (target, from) = crate::handoff_pair().unwrap();
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        let fd = a.as_raw_fd();
        send_plain(target.as_raw_fd(), &encode_reply(42, 8080, Ok(()))).unwrap();
        crate::handoff::send_with_fd(target.as_fd(), &9u16.to_be_bytes(), fd).unwrap();
        send_plain(
            target.as_raw_fd(),
            &encode_reply(43, 9, Err(ForwardError::SetupFailed)),
        )
        .unwrap();
        // A frame of another version: dropped.
        let mut stale = encode_reply(44, 9, Ok(()));
        stale[0] = 9;
        send_plain(target.as_raw_fd(), &stale).unwrap();
        crate::handoff::send_with_fd(target.as_fd(), &10u16.to_be_bytes(), fd).unwrap();
        let next = || receive_handoff(from.as_fd()).unwrap().unwrap();
        assert!(matches!(
            next(),
            Handed::Reply {
                request_id: 42,
                inner_port: 8080,
                result: Ok(())
            }
        ));
        assert!(matches!(next(), Handed::Connection { inner_port: 9, .. }));
        assert!(matches!(
            next(),
            Handed::Reply {
                request_id: 43,
                inner_port: 9,
                result: Err(ForwardError::SetupFailed)
            }
        ));
        // `receive_connection` skips the stale frame and the replies before the connection.
        send_plain(target.as_raw_fd(), &encode_reply(45, 1, Ok(()))).unwrap();
        crate::handoff::send_with_fd(target.as_fd(), &11u16.to_be_bytes(), fd).unwrap();
        let (port, _) = crate::receive_connection(from.as_fd()).unwrap().unwrap();
        assert_eq!(port, 10);
        let (port, _) = crate::receive_connection(from.as_fd()).unwrap().unwrap();
        assert_eq!(port, 11);
        // A closed end reads as the end on Linux's SOCK_SEQPACKET (macOS's datagrams reset).
        drop(target);
        #[cfg(target_os = "linux")]
        assert!(receive_handoff(from.as_fd()).unwrap().is_none());
    }

    #[test]
    fn add_and_remove_only_send_their_request() {
        let (target, from) = crate::handoff_pair().unwrap();
        add_forward(from.as_fd(), 5, 8080).unwrap();
        remove_forward(from.as_fd(), 6, 8080).unwrap();
        let mut data = [0u8; 16];
        let first = receive_message(target.as_fd(), &mut data).unwrap();
        assert_eq!(
            decode_request(&data[..first.len]),
            Some(Request {
                op: OP_ADD,
                request_id: 5,
                inner_port: 8080
            })
        );
        let second = receive_message(target.as_fd(), &mut data).unwrap();
        assert_eq!(
            decode_request(&data[..second.len]),
            Some(Request {
                op: OP_REMOVE,
                request_id: 6,
                inner_port: 8080
            })
        );
    }
}
