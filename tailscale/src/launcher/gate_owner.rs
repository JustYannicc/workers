//! Whose listener a route's gate port is, checked before the proxy front relays to it.
//!
//! The gate ports (1055 and up by default) are the tailscale worker's while it runs. While it is
//! down or restarting they are free, and any local process could bind one and receive what a
//! routed worker sends through its route. So before relaying, the front looks the port's
//! listener up in `/proc/net/tcp` and `/proc/net/tcp6` (Linux) and relays only when every
//! listener a connection to `127.0.0.1:<port>` could reach belongs to the launcher's own uid.
//! Otherwise it refuses the connection, says why, and counts it as a failure.
//!
//! A process of the same uid is trusted: every worker runs as that user, and one that could
//! bind the port could equally rewrite the worker's binary or its state. The check keeps out
//! other users, not other programs of the same one.
//!
//! An answer holds for [`FRESH`]; a failed connect forgets it, so the next connection looks
//! again. Elsewhere than Linux there is no table to read and the check always passes, which is
//! moot: a routed worker refuses to start there.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a verified listener is trusted without looking again.
pub const FRESH: Duration = Duration::from_secs(2);

/// `TCP_LISTEN` in the `st` column.
const LISTEN: &str = "0A";

/// Checks gate ports against the launcher's own uid, caching what it verified.
pub struct GateOwner {
    uid: u32,
    verified: Mutex<HashMap<u16, Instant>>,
    /// The last refusal said, so each new reason is said once.
    said: Mutex<Option<String>>,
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
            verified: Mutex::new(HashMap::new()),
            said: Mutex::new(None),
        }
    }

    /// Whether the listener on `127.0.0.1:<port>` is the launcher's uid's; `Err` says why not.
    pub fn check(&self, port: u16) -> Result<(), String> {
        if !cfg!(target_os = "linux") {
            return Ok(());
        }
        if self
            .verified
            .lock()
            .unwrap()
            .get(&port)
            .is_some_and(|at| at.elapsed() < FRESH)
        {
            return Ok(());
        }
        let mut uids = Vec::new();
        for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
            match std::fs::read_to_string(table) {
                Ok(text) => uids.extend(listener_uids(&text, port)),
                // No IPv6 on this host: nothing listens there.
                Err(_) if table.ends_with('6') => {}
                Err(error) => {
                    return self.refused(format!(
                        "{table} cannot be read ({error}), so the owner of gate port {port} is unknown; refusing to relay"
                    ));
                }
            }
        }
        match verdict(&uids, self.uid, port) {
            Ok(()) => {
                self.verified.lock().unwrap().insert(port, Instant::now());
                Ok(())
            }
            Err(why) => self.refused(why),
        }
    }

    /// A connect to `port` failed: look again next time.
    pub fn forget(&self, port: u16) {
        self.verified.lock().unwrap().remove(&port);
    }

    fn refused(&self, why: String) -> Result<(), String> {
        let mut said = self.said.lock().unwrap();
        if said.as_ref() != Some(&why) {
            eprintln!("tailscale egress-run: {why}");
            *said = Some(why.clone());
        }
        Err(why)
    }
}

/// Whether listeners of `uids` on `port` may receive a routed worker's traffic.
pub fn verdict(uids: &[u32], own: u32, port: u16) -> Result<(), String> {
    if uids.is_empty() {
        return Err(format!(
            "nothing listens on gate port {port}: the tailscale worker is not running there; refusing to relay"
        ));
    }
    if let Some(other) = uids.iter().find(|uid| **uid != own) {
        return Err(format!(
            "gate port {port} is held by uid {other}, not this launcher's uid {own}: the tailscale worker does not hold it; refusing to relay"
        ));
    }
    Ok(())
}

/// The uids of every listening socket in a `/proc/net/tcp` or `/proc/net/tcp6` table that a
/// connection to `127.0.0.1:<port>` could reach: one bound to `127.0.0.1`, to every address
/// (`0.0.0.0`, `::`), or to `::ffff:127.0.0.1`. A `::` socket that takes IPv6 only is counted
/// too, since the table does not say: a stricter answer, never a looser one.
pub fn listener_uids(table: &str, port: u16) -> Vec<u32> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (local, state, uid) = (fields.get(1)?, fields.get(3)?, fields.get(7)?);
            if *state != LISTEN {
                return None;
            }
            let (address, at) = local.split_once(':')?;
            if u16::from_str_radix(at, 16).ok()? != port {
                return None;
            }
            reaches_loopback(decode(address)?).then(|| uid.parse().ok())?
        })
        .collect()
}

fn reaches_loopback(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4 == Ipv4Addr::LOCALHOST || v4.is_unspecified(),
        IpAddr::V6(v6) => v6.is_unspecified() || v6.to_ipv4_mapped() == Some(Ipv4Addr::LOCALHOST),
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

    /// A `/proc/net/tcp` as a little-endian Linux prints it: uid 1000's listener on
    /// 127.0.0.1:1055 (0x041F), uid 1001's on 0.0.0.0:1056, uid 1000's on 127.0.0.2:1057 (not
    /// reached at 127.0.0.1), an established connection on 1055 of uid 1001, and uid 1000's
    /// listener on 1058 beside uid 1001's on 0.0.0.0:1058.
    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:041F 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 40001 1 0000000000000000 100 0 0 10 0
   1: 00000000:0420 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 40002 1 0000000000000000 100 0 0 10 0
   2: 0200007F:0421 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 40003 1 0000000000000000 100 0 0 10 0
   3: 0100007F:041F 0100007F:D431 01 00000000:00000000 00:00000000 00000000  1001        0 40004 1 0000000000000000 20 4 30 10 -1
   4: 0100007F:0422 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 40005 1 0000000000000000 100 0 0 10 0
   5: 00000000:0422 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 40006 1 0000000000000000 100 0 0 10 0
";

    /// `/proc/net/tcp6`: uid 1002 on `[::]:1059`, uid 1000 on `[::ffff:127.0.0.1]:1060`, uid
    /// 1002 on `[::1]:1061` (an IPv6 address, which 127.0.0.1 never reaches).
    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000000000000:0423 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1002        0 50001 1 0000000000000000 100 0 0 10 0
   1: 0000000000000000FFFF00000100007F:0424 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 50002 1 0000000000000000 100 0 0 10 0
   2: 00000000000000000000000001000000:0425 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1002        0 50003 1 0000000000000000 100 0 0 10 0
";

    #[test]
    fn the_listeners_a_loopback_connection_reaches_are_read_with_their_uids() {
        assert_eq!(
            listener_uids(TCP, 1055),
            [1000],
            "the connection is not a listener"
        );
        assert_eq!(
            listener_uids(TCP, 1056),
            [1001],
            "0.0.0.0 takes 127.0.0.1 too"
        );
        assert!(
            listener_uids(TCP, 1057).is_empty(),
            "127.0.0.2 is not 127.0.0.1"
        );
        assert_eq!(listener_uids(TCP, 1058), [1000, 1001]);
        assert!(listener_uids(TCP, 9999).is_empty());
        assert_eq!(listener_uids(TCP6, 1059), [1002], ":: takes mapped IPv4");
        assert_eq!(listener_uids(TCP6, 1060), [1000]);
        assert!(listener_uids(TCP6, 1061).is_empty(), "::1 is not 127.0.0.1");
    }

    #[test]
    fn only_listeners_of_the_launchers_own_uid_pass() {
        assert!(verdict(&listener_uids(TCP, 1055), 1000, 1055).is_ok());
        let other = verdict(&listener_uids(TCP, 1056), 1000, 1056).unwrap_err();
        assert_eq!(
            other,
            "gate port 1056 is held by uid 1001, not this launcher's uid 1000: the tailscale worker does not hold it; refusing to relay"
        );
        // Ours on 127.0.0.1 and another uid's on every address: refused, both could answer.
        assert!(verdict(&listener_uids(TCP, 1058), 1000, 1058).is_err());
        let none = verdict(&listener_uids(TCP, 1057), 1000, 1057).unwrap_err();
        assert!(
            none.starts_with("nothing listens on gate port 1057"),
            "{none}"
        );
    }

    #[test]
    fn a_verified_port_is_trusted_briefly_and_forgotten_after_a_failed_connect() {
        let owner = GateOwner::new(1000);
        owner.verified.lock().unwrap().insert(1055, Instant::now());
        assert!(owner.check(1055).is_ok(), "cached");
        owner.forget(1055);
        assert!(owner.verified.lock().unwrap().get(&1055).is_none());
    }
}
