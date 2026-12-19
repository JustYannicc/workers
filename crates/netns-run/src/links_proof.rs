//! The interface check's tests that the CI proof also runs against the launcher before these
//! checks (`src/links.rs` there with this file added as its `proof` module), to show each one
//! failing there: they use only what that launcher had, and define the rest themselves. Each
//! prints `netns-run-check: <what>` as it reaches the check that decides it, and
//! `netns-run-passed: <name>` at its end.

use std::cell::Cell;
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use super::*;

/// The kernel's `IFF_LOOPBACK`, as `rtnetlink(7)` has it.
const LOOPBACK_FLAG: u32 = 8;
/// The bit the helper sets in a record's length for an answer cut short by its buffer.
const CUT_SHORT: u32 = 1 << 31;

/// A netlink message of `kind` with `body` and sequence number `seq`, as the kernel lays it out.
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

/// A link message for interface `index` named `name` with `flags`, answering request `seq`.
fn link(index: u32, name: &str, flags: u32, seq: u32) -> Vec<u8> {
    let mut body = vec![0u8; 16];
    body[4..8].copy_from_slice(&index.to_ne_bytes());
    body[8..12].copy_from_slice(&flags.to_ne_bytes());
    let value = format!("{name}\0");
    body.extend_from_slice(&((4 + value.len()) as u16).to_ne_bytes());
    body.extend_from_slice(&IFLA_IFNAME.to_ne_bytes());
    body.extend_from_slice(value.as_bytes());
    body.resize(align(body.len()), 0);
    message(RTM_NEWLINK, seq, &body)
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

/// Both answers, each with its end: `links` to the first request, `addresses` to the second.
fn answers(links: &[Vec<u8>], addresses: &[Vec<u8>]) -> Vec<u8> {
    let mut first = links.to_vec();
    first.push(message(NLMSG_DONE, 1, &0i32.to_ne_bytes()));
    let mut second = addresses.to_vec();
    second.push(message(NLMSG_DONE, 2, &0i32.to_ne_bytes()));
    [record(&first), record(&second)].concat()
}

#[test]
fn lo_is_the_loopback_device_by_its_flag_not_by_its_name_alone() {
    let up = IFF_UP | 0x40;
    let real = parse(&answers(
        &[link(1, "lo", up | LOOPBACK_FLAG, 1)],
        &[address(1)],
    ))
    .unwrap();
    assert_eq!(only_lo(&real), Ok(()));
    // A device that is up, holds an address and is called lo, but is not the loopback device.
    let named = parse(&answers(&[link(1, "lo", up, 1)], &[address(1)])).unwrap();
    println!("netns-run-check: lo-flag");
    assert!(
        only_lo(&named).is_err(),
        "a device named lo without the loopback flag was taken for lo: {named:?}"
    );
    println!("netns-run-passed: lo_is_the_loopback_device_by_its_flag_not_by_its_name_alone");
}

#[test]
fn an_answer_to_no_request_of_the_helpers_is_refused() {
    let lo = IFF_UP | 0x40 | LOOPBACK_FLAG;
    let stray = answers(&[link(1, "lo", lo, 1), link(2, "eth0", IFF_UP, 7)], &[]);
    println!("netns-run-check: netlink-seq");
    let parsed = parse(&stray);
    assert!(
        parsed.is_err(),
        "a link message with sequence number 7 was taken as an answer: {parsed:?}"
    );
    println!("netns-run-passed: an_answer_to_no_request_of_the_helpers_is_refused");
}

#[test]
fn an_answer_cut_short_by_the_helpers_buffer_is_refused_as_such() {
    // What the helper writes when the kernel's answer did not fit (MSG_TRUNC): the flagged
    // length of what it read, and nothing after, since what it read ends mid-answer.
    let cut = (65536u32 | CUT_SHORT).to_ne_bytes().to_vec();
    println!("netns-run-check: netlink-trunc");
    let refused = parse(&cut).unwrap_err();
    assert!(
        refused.contains("MSG_TRUNC"),
        "an answer cut short by the buffer is not told apart: {refused}"
    );
    println!("netns-run-passed: an_answer_cut_short_by_the_helpers_buffer_is_refused_as_such");
}

thread_local! {
    /// Set on the thread whose fork's child must hang. A forked child is a copy of the thread
    /// that forked, its thread-locals included, so only that thread's child sees it set.
    static STALL_CHILD: Cell<bool> = const { Cell::new(false) };
}

/// In every forked child, before it goes on: the child of the thread that set [`STALL_CHILD`]
/// hangs before it answers, for 40 s at most.
extern "C" fn after_fork_in_child() {
    if STALL_CHILD.with(Cell::get) {
        for _ in 0..40 {
            // SAFETY: sleep(3) is async-signal-safe.
            unsafe { libc::sleep(1) };
        }
        // SAFETY: _exit(2) ends this forked child without running the parent's exit handlers.
        unsafe { libc::_exit(9) };
    }
}

#[test]
fn a_helper_that_never_answers_is_killed_within_the_wait() {
    static HANDLERS: std::sync::Once = std::sync::Once::new();
    HANDLERS.call_once(|| {
        // SAFETY: the handler reads a thread-local with a constant initialiser and calls only
        // sleep(3) and _exit(2).
        let set = unsafe { libc::pthread_atfork(None, None, Some(after_fork_in_child)) };
        assert_eq!(set, 0, "pthread_atfork");
    });
    let user = std::fs::File::open("/proc/self/ns/user").unwrap();
    let net = std::fs::File::open("/proc/self/ns/net").unwrap();
    let (sent, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        STALL_CHILD.with(|stall| stall.set(true));
        let started = Instant::now();
        let links = of(user.as_fd(), net.as_fd());
        let _ = sent.send((links, started.elapsed()));
    });
    println!("netns-run-check: helper-wait");
    let Ok((links, took)) = answer.recv_timeout(Duration::from_secs(30)) else {
        panic!("the launcher still waits on a helper that never answers, after 30 s");
    };
    let refused = links.unwrap_err();
    assert!(refused.contains("did not answer"), "{refused}");
    assert!(took < Duration::from_secs(15), "it took {took:?}");
    println!("netns-run-passed: a_helper_that_never_answers_is_killed_within_the_wait");
}
