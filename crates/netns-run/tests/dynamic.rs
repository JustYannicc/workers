//! Dynamic forwards on Linux, through the `netns-run` binary: ports added to and removed from a
//! running namespace over the hand-off pair, the order of replies and connections, the errors,
//! and the end of a run with ports still forwarded.
#![cfg(target_os = "linux")]

mod support;

use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use netns_run::{ForwardError, Handed};
use support::*;

/// The child: one command per line on standard input, one answer line per command on standard
/// output. `connect PORT TAG` (the first line the server sends, or `failed …`), `burst PORT N TAG`
/// (N connections at once, in the background: `TAG => served=K`), `loop PORT N TAG` (N one after
/// another, in the background), `bind PORT` (held open), `exit CODE`.
const CHILD: &str = r#"
import socket, sys, threading
held = []
def one(port):
    try:
        s = socket.create_connection(("127.0.0.1", port), timeout=10)
        s.settimeout(10)
        got = s.makefile("rb").readline().decode().strip()
        return got or "closed"
    except OSError as e:
        return "failed " + type(e).__name__
def burst(port, n, tag):
    results = [None] * n
    def run(i):
        results[i] = one(port)
    threads = [threading.Thread(target=run, args=(i,)) for i in range(n)]
    for t in threads: t.start()
    for t in threads: t.join()
    print(tag, "=> served=%d" % sum(1 for r in results if r.startswith("dyn:")), flush=True)
def sequence(port, n, tag):
    print(tag, "=> served=%d" % sum(1 for _ in range(n) if one(port).startswith("dyn:")), flush=True)
print("ready", flush=True)
for line in sys.stdin:
    words = line.split()
    if not words: continue
    if words[0] == "connect":
        print(words[2], "=>", one(int(words[1])), flush=True)
    elif words[0] == "burst":
        threading.Thread(target=burst, args=(int(words[1]), int(words[2]), words[3])).start()
    elif words[0] == "loop":
        threading.Thread(target=sequence, args=(int(words[1]), int(words[2]), words[3])).start()
    elif words[0] == "bind":
        s = socket.socket(); s.bind(("127.0.0.1", int(words[1]))); s.listen(); held.append(s)
        print("bound", words[1], flush=True)
    elif words[0] == "exit":
        sys.stdout.flush(); import os; os._exit(int(words[1]))
"#;

/// What the caller's end of the pair delivered, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    Connection(u16),
    Reply {
        id: u64,
        port: u16,
        result: Result<(), ForwardError>,
    },
}

/// A launcher running the child with dynamic forwards to a pair whose other end this holds.
struct Running {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    events: Receiver<Event>,
    seen: Vec<Event>,
    to: OwnedFd,
    reader: Option<std::thread::JoinHandle<()>>,
    target: Option<OwnedFd>,
    next: u64,
    marker: String,
}

impl Running {
    /// Starts the launcher with `static_ports` forwarded to the pair too.
    fn start(name: &str, static_ports: &[u16]) -> Self {
        let dir = scratch(name);
        let script = dir.join("child.py");
        std::fs::write(&script, CHILD).unwrap();
        let (target, from) = netns_run::handoff_pair().unwrap();
        let to = from.try_clone().unwrap();
        let fd = target.as_raw_fd();
        let marker = marker(name);
        let mut command = Command::new(LAUNCHER);
        for port in static_ports {
            command.args(["--forward", &format!("127.0.0.1:{port}=fd:{fd}")]);
        }
        command
            .args(["--dynamic-forwards", &format!("fd:{fd}"), "--"])
            .args(["python3", &script.display().to_string(), &marker])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        // SAFETY: fcntl(2) between fork and exec, on a descriptor this process holds.
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = send.send(line);
            }
        });
        // The single reader: every connection is served with `dyn:<port>`, every event kept.
        let (record, events) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            while let Ok(Some(handed)) = netns_run::receive_handoff(from.as_fd()) {
                let event = match handed {
                    Handed::Connection { inner_port, socket } => {
                        let mut stream = std::net::TcpStream::from(socket);
                        // One write: a reader that takes the first segment gets the whole line.
                        let _ = stream.write_all(format!("dyn:{inner_port}\n").as_bytes());
                        Event::Connection(inner_port)
                    }
                    Handed::Reply {
                        request_id,
                        inner_port,
                        result,
                    } => Event::Reply {
                        id: request_id,
                        port: inner_port,
                        result,
                    },
                };
                let _ = record.send(event);
            }
        });
        let mut running = Self {
            child,
            stdin,
            lines,
            events,
            seen: Vec::new(),
            to,
            reader: Some(reader),
            target: Some(target),
            next: 1,
            marker,
        };
        running.line("ready");
        running
    }

    fn say(&mut self, command: &str) {
        writeln!(self.stdin, "{command}").unwrap();
    }

    /// Waits up to 30 s for a line starting with `prefix`; the rest of it.
    fn line(&mut self, prefix: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(line) if line.starts_with(prefix) => {
                    return line[prefix.len()..].trim_start_matches(" => ").to_string();
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        panic!("no `{prefix}` line from the child");
    }

    /// Runs `connect PORT TAG` in the child and returns what it got.
    fn connect(&mut self, port: u16, tag: &str) -> String {
        self.say(&format!("connect {port} {tag}"));
        self.line(tag)
    }

    fn request(&mut self, add: bool, port: u16) -> u64 {
        let id = self.next;
        self.next += 1;
        let send = if add {
            netns_run::add_forward
        } else {
            netns_run::remove_forward
        };
        send(self.to.as_fd(), id, port).unwrap();
        id
    }

    /// Waits up to 30 s for the reply to `id`, keeping every event on the way.
    fn reply(&mut self, id: u64) -> Result<(), ForwardError> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(result) = self.seen.iter().find_map(|event| match event {
                Event::Reply {
                    id: got, result, ..
                } if *got == id => Some(*result),
                _ => None,
            }) {
                return result;
            }
            let left = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_else(|| panic!("no reply to request {id}: {:?}", self.seen));
            match self.events.recv_timeout(left) {
                Ok(event) => self.seen.push(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("the pair closed before the reply to {id}: {:?}", self.seen)
                }
            }
        }
    }

    fn add(&mut self, port: u16) -> Result<(), ForwardError> {
        let id = self.request(true, port);
        self.reply(id)
    }

    fn remove(&mut self, port: u16) -> Result<(), ForwardError> {
        let id = self.request(false, port);
        self.reply(id)
    }

    /// Takes every event that arrives within `quiet`.
    fn settle(&mut self, quiet: Duration) {
        while let Ok(event) = self.events.recv_timeout(quiet) {
            self.seen.push(event);
        }
    }

    /// Where the reply to `id` is among the events seen.
    fn position_of_reply(&self, id: u64) -> usize {
        self.seen
            .iter()
            .position(|event| matches!(event, Event::Reply { id: got, .. } if *got == id))
            .unwrap()
    }

    fn connections_to(&self, port: u16, within: std::ops::Range<usize>) -> usize {
        self.seen[within]
            .iter()
            .filter(|event| **event == Event::Connection(port))
            .count()
    }

    /// Ends the child with `code`, waits for the launcher, closes this side's copy of the
    /// target, and waits for the reader to see the end. Returns the launcher's exit code.
    fn finish(mut self, code: i32) -> Option<i32> {
        self.say(&format!("exit {code}"));
        let status = self.child.wait().unwrap();
        drop(self.target.take());
        let reader = self.reader.take().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !reader.is_finished() {
            assert!(
                Instant::now() < deadline,
                "the pair did not close after the run"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        reader.join().unwrap();
        none_left(&self.marker).unwrap();
        status.code()
    }
}

impl Drop for Running {
    /// A test that failed part way leaves no launcher running.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Ports inside the namespace, which has its own loopback: any numbers will do.
const P: u16 = 20_001;
const Q: u16 = 20_002;
const S: u16 = 20_100;

#[test]
fn a_port_is_reachable_only_after_its_add_is_answered() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-add", &[]);
    assert!(
        run.connect(P, "before").starts_with("failed"),
        "nothing listens yet"
    );
    let id = run.request(true, P);
    assert_eq!(run.reply(id), Ok(()));
    assert_eq!(run.connect(P, "after"), format!("dyn:{P}"));
    run.settle(Duration::from_millis(300));
    let at = run.position_of_reply(id);
    assert_eq!(run.connections_to(P, 0..at), 0, "{:?}", run.seen);
    assert_eq!(
        run.connections_to(P, at..run.seen.len()),
        1,
        "{:?}",
        run.seen
    );
    assert_eq!(run.finish(0), Some(0));
    passed("a_port_is_reachable_only_after_its_add_is_answered");
}

#[test]
fn a_remove_answers_after_every_connection_it_accepted_and_none_follow() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-remove", &[]);
    assert_eq!(run.add(P), Ok(()));
    // Fifty connections at once, the remove while they arrive.
    run.say(&format!("burst {P} 50 burst"));
    std::thread::sleep(Duration::from_millis(20));
    let id = run.request(false, P);
    assert_eq!(run.reply(id), Ok(()));
    let served: usize = run
        .line("burst")
        .trim_start_matches("served=")
        .parse()
        .unwrap();
    assert!(
        run.connect(P, "after").starts_with("failed"),
        "the port is closed after its remove"
    );
    run.settle(Duration::from_millis(500));
    let at = run.position_of_reply(id);
    assert_eq!(
        run.connections_to(P, at..run.seen.len()),
        0,
        "{:?}",
        run.seen
    );
    // Every connection served was handed over before the reply.
    assert_eq!(run.connections_to(P, 0..at), served, "{:?}", run.seen);
    assert_eq!(run.finish(0), Some(0));
    passed("a_remove_answers_after_every_connection_it_accepted_and_none_follow");
}

#[test]
fn duplicate_adds_unknown_removes_bad_ports_and_capacity_are_answered() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-errors", &[S]);
    assert_eq!(run.add(P), Ok(()));
    assert_eq!(run.add(P), Err(ForwardError::AlreadyExists));
    assert_eq!(
        run.connect(P, "kept"),
        format!("dyn:{P}"),
        "the duplicate replaced nothing"
    );
    assert_eq!(
        run.add(S),
        Err(ForwardError::AlreadyExists),
        "a static port"
    );
    assert_eq!(run.remove(Q), Ok(()), "an unknown port");
    assert_eq!(run.remove(Q), Ok(()), "again");
    assert_eq!(run.add(0), Err(ForwardError::InvalidPort));
    assert_eq!(run.remove(0), Err(ForwardError::InvalidPort));
    assert_eq!(
        run.remove(S),
        Err(ForwardError::InvalidPort),
        "a static port stays"
    );
    assert_eq!(run.connect(S, "static"), format!("dyn:{S}"));
    // The child holds a port: it cannot be listened on.
    run.say(&format!("bind {Q}"));
    run.line("bound");
    assert_eq!(run.add(Q), Err(ForwardError::SetupFailed));
    // One static and P: 62 more fit, then none.
    let more: Vec<u16> = (0..62).map(|n| 21_000 + n).collect();
    for port in &more {
        assert_eq!(run.add(*port), Ok(()), "port {port}");
    }
    assert_eq!(run.add(22_000), Err(ForwardError::Capacity));
    assert_eq!(run.remove(more[0]), Ok(()));
    assert_eq!(run.add(22_000), Ok(()), "room again after a remove");
    assert_eq!(run.connect(22_000, "last"), "dyn:22000");
    assert_eq!(run.finish(0), Some(0));
    passed("duplicate_adds_unknown_removes_bad_ports_and_capacity_are_answered");
}

#[test]
fn controls_interleaved_with_connections_lose_neither() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-interleaved", &[S]);
    run.say(&format!("loop {S} 200 static"));
    let mut ids = Vec::new();
    for round in 0..20u16 {
        let port = 23_000 + round % 5;
        for add in [true, false] {
            let id = run.request(add, port);
            ids.push(id);
            assert_eq!(run.reply(id), Ok(()), "round {round}");
        }
    }
    assert_eq!(run.line("static"), "served=200");
    run.settle(Duration::from_millis(300));
    assert_eq!(
        run.connections_to(S, 0..run.seen.len()),
        200,
        "{:?}",
        run.seen
    );
    let replies: Vec<u64> = run
        .seen
        .iter()
        .filter_map(|event| match event {
            Event::Reply { id, .. } => Some(*id),
            Event::Connection(_) => None,
        })
        .collect();
    assert_eq!(replies, ids, "one reply per request, in order");
    assert_eq!(run.finish(0), Some(0));
    passed("controls_interleaved_with_connections_lose_neither");
}

#[test]
fn a_run_that_ends_with_ports_forwarded_closes_the_pair_and_leaves_nothing() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-shutdown", &[]);
    assert_eq!(run.add(P), Ok(()));
    assert_eq!(run.add(Q), Ok(()));
    assert_eq!(run.connect(Q, "live"), format!("dyn:{Q}"));
    assert_eq!(run.finish(5), Some(5));
    passed("a_run_that_ends_with_ports_forwarded_closes_the_pair_and_leaves_nothing");
}

#[test]
fn a_spec_with_dynamic_forwards_to_a_stream_socket_or_two_descriptors_is_refused() {
    if !namespaces() {
        return;
    }
    let stream = std::os::unix::net::UnixStream::pair().unwrap().0;
    let (target, _from) = netns_run::handoff_pair().unwrap();
    let run = |args: Vec<String>, keep: Vec<i32>| {
        let mut command = Command::new(LAUNCHER);
        command.args(args).args(["--", "true"]);
        // SAFETY: fcntl(2) between fork and exec, on descriptors this process holds.
        unsafe {
            command.pre_exec(move || {
                for fd in &keep {
                    libc::fcntl(*fd, libc::F_SETFD, 0);
                }
                Ok(())
            });
        }
        command.output().unwrap()
    };
    let s = stream.as_raw_fd();
    let out = run(
        vec!["--dynamic-forwards".into(), format!("fd:{s}")],
        vec![s],
    );
    assert_eq!(out.status.code(), Some(78), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("SOCK_SEQPACKET"),
        "{out:?}"
    );
    let t = target.as_raw_fd();
    let out = run(
        vec![
            "--forward".into(),
            format!("127.0.0.1:9=fd:{s}"),
            "--dynamic-forwards".into(),
            format!("fd:{t}"),
        ],
        vec![s, t],
    );
    assert_eq!(out.status.code(), Some(64), "{out:?}");
    passed("a_spec_with_dynamic_forwards_to_a_stream_socket_or_two_descriptors_is_refused");
}

#[test]
fn a_dynamic_add_of_a_port_below_1024_is_listened_on() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-low", &[]);
    checking("low-port");
    assert_eq!(run.add(80), Ok(()), "a dynamic add of port 80");
    assert_eq!(run.connect(80, "low"), "dyn:80");
    assert_eq!(run.remove(80), Ok(()));
    assert_eq!(run.finish(0), Some(0));
    passed("a_dynamic_add_of_a_port_below_1024_is_listened_on");
}

#[test]
fn an_answer_that_never_comes_closes_the_pair_instead_of_wedging_it() {
    if !namespaces() {
        return;
    }
    let mut run = Running::start("dyn-lost", &[]);
    // The launcher inside stops (as one that hangs would): the request reaches it, and no
    // answer comes back.
    let inner = inner_launcher(&run.marker);
    kill(inner, libc::SIGSTOP);
    let id = run.request(true, P);
    checking("lost-answer");
    let deadline = Instant::now() + Duration::from_secs(60);
    let ended = loop {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break false;
        };
        match run.events.recv_timeout(left) {
            Ok(event) => run.seen.push(event),
            Err(RecvTimeoutError::Disconnected) => break true,
            Err(RecvTimeoutError::Timeout) => break false,
        }
    };
    kill(inner, libc::SIGCONT);
    assert!(
        ended,
        "no reply and no end within 60 s after a request the inner never answered: the control path is wedged ({:?})",
        run.seen
    );
    assert!(
        !run.seen
            .iter()
            .any(|e| matches!(e, Event::Reply { id: got, .. } if *got == id)),
        "a reply for a request whose outcome is unknown: {:?}",
        run.seen
    );
    // The namespace and its child run on, and end as before.
    assert_eq!(run.finish(0), Some(0));
    passed("an_answer_that_never_comes_closes_the_pair_instead_of_wedging_it");
}
