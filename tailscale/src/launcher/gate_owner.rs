//! Whose socket took the proxy front's connection to a route's gate port, checked after the
//! connect and before a byte goes through it.
//!
//! The gate ports (1055 and up by default) are the tailscale worker's while it runs. While it is
//! down or restarting they are free, and any local process could bind one and receive what a
//! routed worker sends through its route. So once the front's connection to `127.0.0.1:<gate>`
//! is open, it looks up the socket at the other end in `/proc/net/tcp` and `/proc/net/tcp6`
//! (Linux): the established entry whose local address is `127.0.0.1:<gate>` (or
//! `::ffff:127.0.0.1:<gate>`, for a listener on `::`) and whose remote address is the front's own
//! end of the connection. That entry is the very socket the connection reached, with the uid of
//! whoever holds it, so there is no gap between a check and a connect for another process to
//! take the port in. The front relays only when that uid is the launcher's own; otherwise it
//! closes the connection, says why, and counts it as a failure.
//!
//! On kernels that read a socket's uid from its file, a connection the other side has not
//! accepted yet shows uid 0, and so does one the other side has already closed (a gate that
//! refuses accepts and closes at once). The front looks again for up to [`CONFIRM_WAIT`]; a
//! side that has closed is let through, since nothing can read what is sent to it, and one
//! still neither the launcher's nor closed is refused.
//!
//! A process of the same uid is trusted: every worker runs as that user, and one that could
//! bind the port could equally rewrite the worker's binary or its state. The check keeps out
//! other users, not other programs of the same one.
//!
//! Elsewhere than Linux there is no table to read and the check always passes, which is moot: a
//! routed worker refuses to start there.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::net::TcpStream;

/// How long the front waits for the gate's side of its connection to show its owner.
pub const CONFIRM_WAIT: Duration = Duration::from_secs(1);

/// `TCP_LISTEN` in the `st` column: a listener, never one side of a connection.
const LISTEN: &str = "0A";

/// Confirms gate connections against the launcher's own uid.
pub struct GateOwner {
    uid: u32,
    /// The last refusal said, so each new reason is said once.
    said: Mutex<Option<String>>,
}

/// Why nothing answered on a gate port.
pub fn nothing_listens(port: u16) -> String {
    format!(
        "nothing listens on gate port {port}: the tailscale worker is not running there; refusing to relay"
    )
}

impl GateOwner {
    /// For the launcher's own uid.
    pub fn ours() -> Self {
        #[cfg(unix)]
        // SAFETY: getuid(2) cannot fail.
        let uid = unsafe { libc::getuid() };
        #[cfg(not(unix))]
        let uid = 0;
        Self::new(uid)
    }

    pub fn new(uid: u32) -> Self {
        Self {
            uid,
            said: Mutex::new(None),
        }
    }

    /// Whether the socket that took `stream`, the front's connection to `127.0.0.1:<gate>`, is
    /// the launcher's uid's; `Err` says why not, and the caller drops the connection.
    pub async fn confirm(&self, stream: &TcpStream, gate: u16) -> Result<(), String> {
        if !cfg!(target_os = "linux") {
            return Ok(());
        }
        let ours = match stream.local_addr() {
            Ok(address) => address.port(),
            Err(error) => {
                return Err(self.refuse(format!(
                    "the front's own end of its connection to gate port {gate} is unknown ({error}); refusing to relay"
                )));
            }
        };
        let deadline = Instant::now() + CONFIRM_WAIT;
        loop {
            let found = tokio::task::spawn_blocking(move || read_accepting_uid(gate, ours))
                .await
                .map_err(|error| error.to_string())
                .and_then(|found| found);
            let uid = match found {
                Ok(uid) => uid,
                Err(error) => return Err(self.refuse(error)),
            };
            match verdict(uid, self.uid, gate) {
                Verdict::Ours => return Ok(()),
                Verdict::NotOurs(why) => return Err(self.refuse(why)),
                // Closed by the other side, whoever it was: what is sent goes nowhere, and the
                // relay sees the gate refuse.
                Verdict::Unsure(_) if peer_closed(stream) => return Ok(()),
                Verdict::Unsure(why) if Instant::now() >= deadline => {
                    return Err(self.refuse(why));
                }
                Verdict::Unsure(_) => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    }

    /// Says `why` on standard error, once per reason, and gives it back.
    pub fn refuse(&self, why: String) -> String {
        let mut said = self.said.lock().unwrap();
        if said.as_ref() != Some(&why) {
            eprintln!("tailscale egress-run: {why}");
            *said = Some(why.clone());
        }
        why
    }
}

/// Whether the other side of `stream` has closed it: a read would end at once.
fn peer_closed(stream: &TcpStream) -> bool {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let mut byte = 0u8;
        // SAFETY: recv(2) peeks at most one byte into `byte`, without blocking or consuming.
        let read = unsafe {
            libc::recv(
                stream.as_raw_fd(),
                (&raw mut byte).cast(),
                1,
                libc::MSG_PEEK | libc::MSG_DONTWAIT,
            )
        };
        let error = std::io::Error::last_os_error().kind();
        read == 0
            || (read < 0
                && matches!(
                    error,
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe
                ))
    }
    #[cfg(not(unix))]
    {
        let _ = stream;
        false
    }
}

/// What the uid found for the gate's side of a connection means.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The launcher's own uid.
    Ours,
    /// Another uid: refused.
    NotOurs(String),
    /// Not there, or uid 0 (not accepted yet, or closed): look again until the wait ends, unless
    /// the other side has closed.
    Unsure(String),
}

/// What `uid`, the gate side's owner if it was found, means for a launcher of uid `own`.
pub fn verdict(uid: Option<u32>, own: u32, port: u16) -> Verdict {
    let held = |uid: u32| {
        format!(
            "gate port {port} is held by uid {uid}, not this launcher's uid {own}: the tailscale worker does not hold it; refusing to relay"
        )
    };
    match uid {
        Some(uid) if uid == own => Verdict::Ours,
        Some(0) => Verdict::Unsure(held(0)),
        Some(uid) => Verdict::NotOurs(held(uid)),
        None => Verdict::Unsure(format!(
            "the socket that took the connection to gate port {port} is not in /proc/net/tcp, so its owner is unknown; refusing to relay"
        )),
    }
}

/// Reads both tables for the gate's side of the connection from the front's port `ours`.
fn read_accepting_uid(gate: u16, ours: u16) -> Result<Option<u32>, String> {
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        match std::fs::read_to_string(table) {
            Ok(text) => {
                if let Some(uid) = accepting_uid(&text, gate, ours) {
                    return Ok(Some(uid));
                }
            }
            // No IPv6 on this host: nothing is there.
            Err(_) if table.ends_with('6') => {}
            Err(error) => {
                return Err(format!(
                    "{table} cannot be read ({error}), so the owner of gate port {gate} is unknown; refusing to relay"
                ));
            }
        }
    }
    Ok(None)
}

/// The uid of the socket in a `/proc/net/tcp` or `/proc/net/tcp6` table that holds the gate's
/// side of a connection from `127.0.0.1:<ours>` to `127.0.0.1:<gate>`: not a listener, local
/// `127.0.0.1:<gate>` (or its IPv4-mapped form), remote `127.0.0.1:<ours>`, in whatever state
/// (established, or closing once its holder closed it). The front's own end of it, local
/// `<ours>` and remote `<gate>`, never matches.
pub fn accepting_uid(table: &str, gate: u16, ours: u16) -> Option<u32> {
    if gate == ours {
        return None;
    }
    table.lines().skip(1).find_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (local, remote, state, uid) = (
            fields.get(1)?,
            fields.get(2)?,
            fields.get(3)?,
            fields.get(7)?,
        );
        if *state == LISTEN || endpoint(local)? != gate || endpoint(remote)? != ours {
            return None;
        }
        uid.parse().ok()
    })
}

/// The port of a loopback endpoint as the kernel prints it (`0100007F:041F`), `None` for any
/// other address.
fn endpoint(text: &str) -> Option<u16> {
    let (address, port) = text.split_once(':')?;
    is_loopback_v4(decode(address)?).then(|| u16::from_str_radix(port, 16).ok())?
}

fn is_loopback_v4(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4 == Ipv4Addr::LOCALHOST,
        IpAddr::V6(v6) => v6.to_ipv4_mapped() == Some(Ipv4Addr::LOCALHOST),
    }
}

/// An address as the kernel prints it: each 32-bit word in hex, in the host's byte order.
fn decode(hex: &str) -> Option<IpAddr> {
    let word = |at: usize| -> Option<[u8; 4]> {
        Some(
            u32::from_str_radix(hex.get(at..at + 8)?, 16)
                .ok()?
                .to_ne_bytes(),
        )
    };
    match hex.len() {
        8 => Some(IpAddr::V4(Ipv4Addr::from(word(0)?))),
        32 => {
            let mut bytes = [0u8; 16];
            for (index, chunk) in bytes.chunks_mut(4).enumerate() {
                chunk.copy_from_slice(&word(index * 8)?);
            }
            Some(IpAddr::V6(Ipv6Addr::from(bytes)))
        }
        _ => None,
    }
}

#[cfg(all(test, target_endian = "little"))]
mod tests {
    use super::*;

    /// A `/proc/net/tcp` as a little-endian Linux prints it, gate port 1055 (0x041F): uid 1000's
    /// listener; the front's end of its connection from 54321 (0xD431), uid 1000; the gate's
    /// side of it, uid 1001 (another user took the port); the gate's side of a connection from
    /// 54322 (0xD432) still in the accept queue, uid 0; and the gate's side of a connection from
    /// 54323 (0xD433) of uid 1000 on 127.0.0.2, which is not the gate.
    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:041F 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 40001 1 0000000000000000 100 0 0 10 0
   1: 0100007F:D431 0100007F:041F 01 00000000:00000000 00:00000000 00000000  1000        0 40002 1 0000000000000000 20 4 30 10 -1
   2: 0100007F:041F 0100007F:D431 01 00000000:00000000 00:00000000 00000000  1001        0 40003 1 0000000000000000 20 4 30 10 -1
   3: 0100007F:041F 0100007F:D432 01 00000000:00000000 00:00000000 00000000     0        0 40004 1 0000000000000000 20 4 30 10 -1
   4: 0200007F:041F 0100007F:D433 01 00000000:00000000 00:00000000 00000000  1000        0 40005 1 0000000000000000 20 4 30 10 -1
";

    /// `/proc/net/tcp6`: the gate's side, on a `::` listener, of a connection from 54324
    /// (0xD434), uid 1000, as an IPv4-mapped address; one in TIME_WAIT (06) from 54325, which
    /// the kernel prints with uid 0; and the `::` listener itself.
    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0000000000000000FFFF00000100007F:041F 0000000000000000FFFF00000100007F:D434 01 00000000:00000000 00:00000000 00000000  1000        0 50001 1 0000000000000000 100 0 0 10 0
   1: 0000000000000000FFFF00000100007F:041F 0000000000000000FFFF00000100007F:D435 06 00000000:00000000 00:00000000 00000000     0        0 0 3 0000000000000000
   2: 00000000000000000000000000000000:041F 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1002        0 50003 1 0000000000000000 100 0 0 10 0
";

    #[test]
    fn the_gate_side_of_the_fronts_connection_is_found_with_its_uid() {
        assert_eq!(
            accepting_uid(TCP, 1055, 54321),
            Some(1001),
            "not our own end"
        );
        assert_eq!(accepting_uid(TCP, 1055, 54322), Some(0), "not accepted yet");
        assert_eq!(
            accepting_uid(TCP, 1055, 54323),
            None,
            "127.0.0.2 is not the gate"
        );
        assert_eq!(accepting_uid(TCP, 1056, 54321), None, "another gate port");
        assert_eq!(
            accepting_uid(TCP, 1055, 1055),
            None,
            "a connection to itself"
        );
        assert_eq!(accepting_uid(TCP6, 1055, 54324), Some(1000), "mapped IPv4");
        assert_eq!(accepting_uid(TCP6, 1055, 54325), Some(0), "closed: uid 0");
        assert_eq!(
            accepting_uid(TCP6, 1055, 0),
            None,
            "a listener is no connection"
        );
    }

    #[test]
    fn only_the_launchers_own_uid_passes() {
        assert_eq!(verdict(Some(1000), 1000, 1055), Verdict::Ours);
        assert_eq!(
            verdict(Some(1001), 1000, 1055),
            Verdict::NotOurs(
                "gate port 1055 is held by uid 1001, not this launcher's uid 1000: the tailscale worker does not hold it; refusing to relay"
                    .into()
            )
        );
        // Not accepted yet, or not listed yet: looked at again, refused when the wait ends.
        assert!(matches!(verdict(Some(0), 1000, 1055), Verdict::Unsure(_)));
        assert!(matches!(verdict(None, 1000, 1055), Verdict::Unsure(_)));
        // A launcher run as root holds uid 0 itself.
        assert_eq!(verdict(Some(0), 0, 1055), Verdict::Ours);
    }
}
