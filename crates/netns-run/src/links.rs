//! The network interfaces of the namespace that reported in, as the outer launcher reads them
//! for itself: each one's name, whether it is up, and how many addresses it holds.
//!
//! `/proc/<pid>/net/dev` names the interfaces but says nothing of their state, and a host with
//! the tunnel modules loaded (`sit`, `ipip`, `ip6_tunnel`, `ip_gre`, …) gives every new network
//! namespace their fallback devices (`sit0`, `tunl0`, `ip6tnl0`, `gre0`, …), down and without an
//! address. So the outer launcher forks a helper that joins the namespace's user namespace (whose
//! owner it is, so it may) and then its network namespace, asks the kernel over `NETLINK_ROUTE`
//! for every link and every address, writes the kernel's answers down a pipe and exits. The
//! helper runs only system calls on buffers made before the fork, since the launcher has other
//! threads; the answers are read here. Nothing in the namespace takes part.

use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const RTM_NEWLINK: u16 = 16;
const RTM_GETLINK: u16 = 18;
const RTM_NEWADDR: u16 = 20;
const RTM_GETADDR: u16 = 22;
const NLM_F_REQUEST: u16 = 1;
const NLM_F_DUMP: u16 = 0x300;
const IFLA_IFNAME: u16 = 3;
const IFF_UP: u32 = 1;
const HEADER: usize = 16;
/// A record the helper writes when a step fails: this marker, the step, the errno.
const FAILED: u32 = u32::MAX;

/// One interface of the namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    pub up: bool,
    pub addresses: usize,
}

/// Refuses unless `lo` is there and is the only interface that is up or holds an address: every
/// other one must be down with no address, as a fallback tunnel device is.
pub fn only_lo(links: &[Link]) -> Result<(), String> {
    if !links.iter().any(|link| link.name == "lo") {
        return Err(format!("it has no lo: {links:?}"));
    }
    let live: Vec<&Link> = links
        .iter()
        .filter(|link| link.name != "lo" && (link.up || link.addresses > 0))
        .collect();
    if !live.is_empty() {
        let named: Vec<String> = live
            .iter()
            .map(|link| {
                format!(
                    "{} ({}, {} address{})",
                    link.name,
                    if link.up { "up" } else { "down" },
                    link.addresses,
                    if link.addresses == 1 { "" } else { "es" }
                )
            })
            .collect();
        return Err(format!(
            "interfaces besides lo are up or hold an address: {}",
            named.join(", ")
        ));
    }
    Ok(())
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_ne_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn align(len: usize) -> usize {
    (len + 3) & !3
}

/// The links and addresses in the kernel's answers, as the helper wrote them: records of a
/// length (u32, native order) and that many bytes of netlink messages.
pub fn parse(written: &[u8]) -> Result<Vec<Link>, String> {
    let mut links: Vec<(u32, Link)> = Vec::new();
    let mut addresses: Vec<u32> = Vec::new();
    let mut done = 0;
    let mut at = 0;
    while at < written.len() {
        if written.len() - at < 4 {
            return Err("a record cut short".to_string());
        }
        let len = u32_at(written, at);
        at += 4;
        if len == FAILED {
            if written.len() - at < 8 {
                return Err("a failure record cut short".to_string());
            }
            let step = u32_at(written, at);
            let errno = u32_at(written, at + 4) as i32;
            let what = [
                "joining its user namespace",
                "joining its network namespace",
                "a netlink socket",
                "asking for its links",
                "asking for its addresses",
                "reading the answer",
            ]
            .get(step as usize)
            .copied()
            .unwrap_or("a step");
            return Err(format!(
                "{what}: {}",
                std::io::Error::from_raw_os_error(errno)
            ));
        }
        let len = len as usize;
        if written.len() - at < len {
            return Err("a record cut short".to_string());
        }
        let mut message = &written[at..at + len];
        at += len;
        while message.len() >= HEADER {
            let size = u32_at(message, 0) as usize;
            if size < HEADER || size > message.len() {
                return Err(format!("a netlink message of {size} bytes"));
            }
            let kind = u16_at(message, 4);
            let body = &message[HEADER..size];
            match kind {
                RTM_NEWLINK => {
                    if body.len() < 16 {
                        return Err("a link message cut short".to_string());
                    }
                    let index = u32_at(body, 4);
                    let flags = u32_at(body, 8);
                    let mut name = None;
                    let mut attrs = &body[16..];
                    while attrs.len() >= 4 {
                        let attr_len = usize::from(u16_at(attrs, 0));
                        if attr_len < 4 || attr_len > attrs.len() {
                            return Err("a link attribute cut short".to_string());
                        }
                        if u16_at(attrs, 2) == IFLA_IFNAME {
                            let value = &attrs[4..attr_len];
                            let end = value.iter().position(|b| *b == 0).unwrap_or(value.len());
                            name = Some(String::from_utf8_lossy(&value[..end]).into_owned());
                        }
                        attrs = &attrs[align(attr_len).min(attrs.len())..];
                    }
                    let name = name.ok_or("a link without a name")?;
                    links.push((
                        index,
                        Link {
                            name,
                            up: flags & IFF_UP != 0,
                            addresses: 0,
                        },
                    ));
                }
                RTM_NEWADDR => {
                    if body.len() < 8 {
                        return Err("an address message cut short".to_string());
                    }
                    addresses.push(u32_at(body, 4));
                }
                NLMSG_DONE => done += 1,
                NLMSG_ERROR => {
                    let errno = if body.len() >= 4 {
                        u32_at(body, 0) as i32
                    } else {
                        0
                    };
                    return Err(format!(
                        "the kernel answered: {}",
                        std::io::Error::from_raw_os_error(-errno)
                    ));
                }
                _ => {}
            }
            message = &message[align(size).min(message.len())..];
        }
    }
    if done != 2 {
        return Err(format!("{done} of the two answers came to an end"));
    }
    for index in addresses {
        let link = links
            .iter_mut()
            .find(|(i, _)| *i == index)
            .ok_or_else(|| format!("an address on interface {index}, which is not listed"))?;
        link.1.addresses += 1;
    }
    Ok(links.into_iter().map(|(_, link)| link).collect())
}

/// A dump request for `kind`, with a family-only body of `body` bytes.
fn request(kind: u16, seq: u32, body: usize) -> Vec<u8> {
    let len = HEADER + body;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&(len as u32).to_ne_bytes());
    out.extend_from_slice(&kind.to_ne_bytes());
    out.extend_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    out.extend_from_slice(&seq.to_ne_bytes());
    out.extend_from_slice(&0u32.to_ne_bytes());
    out.resize(len, 0);
    out
}

/// Whether `data` holds the end of a dump (or an error) for `seq`.
fn ends(data: &[u8], seq: u32) -> bool {
    let mut message = data;
    while message.len() >= HEADER {
        let size = u32_at(message, 0) as usize;
        if size < HEADER || size > message.len() {
            return true;
        }
        let kind = u16_at(message, 4);
        if u32_at(message, 8) == seq && (kind == NLMSG_DONE || kind == NLMSG_ERROR) {
            return true;
        }
        message = &message[align(size).min(message.len())..];
    }
    false
}

/// Writes all of `data` to `out`, or ends the helper. Async-signal-safe.
fn write_all(out: libc::c_int, data: &[u8]) {
    let mut sent = 0;
    while sent < data.len() {
        // SAFETY: write(2) of a buffer that outlives the call; _exit(2) when it cannot.
        unsafe {
            let n = libc::write(out, data[sent..].as_ptr().cast(), data.len() - sent);
            if n <= 0 {
                libc::_exit(3);
            }
            sent += n as usize;
        }
    }
}

/// Says step `step` failed, with the errno it left, and ends the helper. Async-signal-safe.
fn fail(out: libc::c_int, step: u32) -> ! {
    let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let mut record = [0u8; 12];
    record[..4].copy_from_slice(&FAILED.to_ne_bytes());
    record[4..8].copy_from_slice(&step.to_ne_bytes());
    record[8..].copy_from_slice(&errno.to_ne_bytes());
    write_all(out, &record);
    // SAFETY: _exit(2) ends the forked helper without running the parent's exit handlers.
    unsafe { libc::_exit(2) }
}

/// The forked helper: only system calls on what was made before the fork. Never returns.
fn helper(
    user: libc::c_int,
    net: libc::c_int,
    out: libc::c_int,
    requests: &[Vec<u8>; 2],
    buffer: &mut [u8],
) -> ! {
    // SAFETY: setns(2), socket(2), send(2) and recv(2) on descriptors and buffers made before
    // the fork.
    unsafe {
        if libc::setns(user, libc::CLONE_NEWUSER) != 0 {
            fail(out, 0);
        }
        if libc::setns(net, libc::CLONE_NEWNET) != 0 {
            fail(out, 1);
        }
        let socket = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        );
        if socket < 0 {
            fail(out, 2);
        }
        for (step, request) in (3u32..).zip(requests) {
            if libc::send(socket, request.as_ptr().cast(), request.len(), 0)
                != request.len() as isize
            {
                fail(out, step);
            }
            let seq = u32_at(request, 8);
            loop {
                let n = libc::recv(socket, buffer.as_mut_ptr().cast(), buffer.len(), 0);
                if n < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    fail(out, 5);
                }
                let got = &buffer[..n as usize];
                write_all(out, &(got.len() as u32).to_ne_bytes());
                write_all(out, got);
                if n == 0 || ends(got, seq) {
                    break;
                }
            }
        }
        libc::_exit(0)
    }
}

/// The interfaces of the network namespace `net`, owned by the user namespace `user`.
pub fn of(user: BorrowedFd, net: BorrowedFd) -> Result<Vec<Link>, String> {
    let requests = [request(RTM_GETLINK, 1, 16), request(RTM_GETADDR, 2, 8)];
    let mut buffer = vec![0u8; 65536];
    let mut fds = [0; 2];
    // SAFETY: pipe2(2) writes two descriptors, owned from here on.
    let (read, write) = unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return Err(format!("no pipe: {}", std::io::Error::last_os_error()));
        }
        (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1]))
    };
    // SAFETY: the forked copy runs only `helper`, which makes system calls on what was made
    // above and ends with _exit(2).
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(format!("no helper: {}", std::io::Error::last_os_error()));
    }
    if pid == 0 {
        helper(
            user.as_raw_fd(),
            net.as_raw_fd(),
            write.as_raw_fd(),
            &requests,
            &mut buffer,
        );
    }
    drop(write);
    let mut written = Vec::new();
    let read_all = std::io::Read::read_to_end(&mut std::fs::File::from(read), &mut written);
    let mut status = 0;
    // SAFETY: waitpid(2) on the helper this process forked.
    while unsafe { libc::waitpid(pid, &raw mut status, 0) } < 0 {
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            break;
        }
    }
    read_all.map_err(|error| format!("reading the helper: {error}"))?;
    parse(&written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A netlink message of `kind` with `body`, as the kernel lays it out.
    fn message(kind: u16, seq: u32, body: &[u8]) -> Vec<u8> {
        let size = HEADER + body.len();
        let mut out = Vec::new();
        out.extend_from_slice(&(size as u32).to_ne_bytes());
        out.extend_from_slice(&kind.to_ne_bytes());
        out.extend_from_slice(&2u16.to_ne_bytes());
        out.extend_from_slice(&seq.to_ne_bytes());
        out.extend_from_slice(&0u32.to_ne_bytes());
        out.extend_from_slice(body);
        out.resize(align(out.len()), 0);
        out
    }

    fn link(index: u32, name: &str, up: bool) -> Vec<u8> {
        let mut body = vec![0u8; 16];
        body[4..8].copy_from_slice(&index.to_ne_bytes());
        body[8..12].copy_from_slice(&(if up { IFF_UP | 0x40 } else { 0x80 }).to_ne_bytes());
        let value = format!("{name}\0");
        body.extend_from_slice(&((4 + value.len()) as u16).to_ne_bytes());
        body.extend_from_slice(&IFLA_IFNAME.to_ne_bytes());
        body.extend_from_slice(value.as_bytes());
        body.resize(align(body.len()), 0);
        message(RTM_NEWLINK, 1, &body)
    }

    fn address(index: u32) -> Vec<u8> {
        let mut body = vec![2u8, 8, 0, 254];
        body.extend_from_slice(&index.to_ne_bytes());
        body.extend_from_slice(&[8, 0, 1, 0, 127, 0, 0, 1]);
        message(RTM_NEWADDR, 2, &body)
    }

    fn record(messages: &[Vec<u8>]) -> Vec<u8> {
        let data: Vec<u8> = messages.concat();
        let mut out = (data.len() as u32).to_ne_bytes().to_vec();
        out.extend_from_slice(&data);
        out
    }

    fn answers(links: &[Vec<u8>], addresses: &[Vec<u8>]) -> Vec<u8> {
        let mut first = links.to_vec();
        first.push(message(NLMSG_DONE, 1, &0i32.to_ne_bytes()));
        let mut second = addresses.to_vec();
        second.push(message(NLMSG_DONE, 2, &0i32.to_ne_bytes()));
        [record(&first), record(&second)].concat()
    }

    #[test]
    fn fallback_tunnel_devices_that_are_down_without_addresses_pass() {
        let tunnels = [
            "sit0", "tunl0", "ip6tnl0", "gre0", "gretap0", "erspan0", "ip_vti0",
        ];
        let mut all = vec![link(1, "lo", true)];
        all.extend(
            tunnels
                .iter()
                .enumerate()
                .map(|(i, n)| link(i as u32 + 2, n, false)),
        );
        let parsed = parse(&answers(&all, &[address(1), address(1)])).unwrap();
        assert_eq!(parsed.len(), 8);
        assert_eq!(
            parsed[0],
            Link {
                name: "lo".into(),
                up: true,
                addresses: 2
            }
        );
        assert!(
            parsed[1..].iter().all(|l| !l.up && l.addresses == 0),
            "{parsed:?}"
        );
        assert_eq!(only_lo(&parsed), Ok(()));
        // `lo` down and bare too, as before the inner launcher brings it up.
        assert_eq!(
            only_lo(&parse(&answers(&[link(1, "lo", false)], &[])).unwrap()),
            Ok(())
        );
    }

    #[test]
    fn another_interface_up_or_with_an_address_is_refused() {
        let up = parse(&answers(&[link(1, "lo", true), link(2, "eth0", true)], &[])).unwrap();
        let refused = only_lo(&up).unwrap_err();
        assert!(refused.contains("eth0 (up, 0 addresses)"), "{refused}");
        let addressed = parse(&answers(
            &[link(1, "lo", true), link(2, "sit0", false)],
            &[address(2)],
        ))
        .unwrap();
        let refused = only_lo(&addressed).unwrap_err();
        assert!(refused.contains("sit0 (down, 1 address)"), "{refused}");
        assert!(only_lo(&parse(&answers(&[link(2, "eth0", false)], &[])).unwrap()).is_err());
    }

    #[test]
    fn answers_that_are_cut_short_failed_or_unfinished_are_refused() {
        let whole = answers(&[link(1, "lo", true)], &[address(1)]);
        assert!(parse(&whole[..whole.len() - 3]).is_err());
        let unfinished = record(&[link(1, "lo", true)]);
        assert!(parse(&unfinished).unwrap_err().contains("came to an end"));
        let error = record(&[message(NLMSG_ERROR, 1, &(-libc::EPERM).to_ne_bytes())]);
        assert!(parse(&error).unwrap_err().contains("the kernel answered"));
        let stray = answers(&[link(1, "lo", true)], &[address(9)]);
        assert!(parse(&stray).unwrap_err().contains("not listed"));
        let mut failed = FAILED.to_ne_bytes().to_vec();
        failed.extend_from_slice(&1u32.to_ne_bytes());
        failed.extend_from_slice(&libc::EPERM.to_ne_bytes());
        assert!(
            parse(&failed)
                .unwrap_err()
                .contains("joining its network namespace")
        );
    }
}
