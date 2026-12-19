//! The namespace on Linux, through the `netns-run` binary (which links the library as any caller
//! would): what the child reaches, its forwards, signals, the child's death with the launcher,
//! leftovers, failing closed, the nested-user-namespace profile, and what the child cannot reach
//! beside the network (the caller's terminal, other socket families, the host's terminals, the
//! cgroup tree).
#![cfg(target_os = "linux")]

mod support;

use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::process::CommandExt;
use std::process::Command;

use support::*;

fn s(text: impl ToString) -> String {
    text.to_string()
}

fn text(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn the_child_reaches_its_forwards_and_nothing_else() {
    if !namespaces() {
        return;
    }
    let dir = scratch("reach");
    // The Unix target lives in a masked folder: reachable through its forward, not by path.
    let hidden = dir.join("hidden");
    std::fs::create_dir(&hidden).unwrap();
    let socket = hidden.join("target.sock");
    unix_banner(&socket, "unix-target");
    let tcp_target = tcp_banner("127.0.0.1:0", "tcp-target");
    let other = tcp_banner("127.0.0.1:0", "other-loopback");
    let name = marker("abstract");
    abstract_banner(&name, "host-abstract");
    let (unix_port, tcp_port) = (free_port(), free_port());
    let mut checks = vec![
        format!("tcp:127.0.0.1:{unix_port}"),
        format!("tcp:127.0.0.1:{tcp_port}"),
        format!("tcp:localhost:{tcp_port}"),
        format!("tcp:127.0.0.1:{}", other.port()),
        format!("unix:{}", socket.display()),
        format!("abstract:{name}"),
        s("tcp:1.1.1.1:443"),
        s("dns:example.com"),
    ];
    let host = host_address();
    if let Some(ip) = host {
        let exposed = tcp_banner("0.0.0.0:0", "host-address");
        checks.push(format!("tcp:{ip}:{}", exposed.port()));
    }
    let args = [
        s("--mask"),
        hidden.display().to_string(),
        s("--forward"),
        format!("127.0.0.1:{unix_port}=unix:{}", socket.display()),
        s("--forward"),
        format!("127.0.0.1:{tcp_port}=tcp:{tcp_target}"),
    ];
    let output = launch(&args, &probe(&dir, &checks));
    let out = text(&output);
    assert!(output.status.success(), "{out}");
    assert_eq!(got(&out, &checks[0]), "unix-target", "{out}");
    assert_eq!(got(&out, &checks[1]), "tcp-target", "{out}");
    assert_eq!(got(&out, &checks[2]), "tcp-target", "{out}");
    for check in &checks[3..] {
        assert!(got(&out, check).starts_with("failed"), "{check}: {out}");
    }
    if host.is_none() {
        eprintln!("this host has no address on a way out; its address was not tried");
    }
    // Control: the same host services answer outside.
    let control = Command::new("python3")
        .args(probe(&dir, &checks[3..6])[1..].iter())
        .output()
        .unwrap();
    let control = text(&control);
    assert_eq!(got(&control, &checks[3]), "other-loopback", "{control}");
    assert_eq!(got(&control, &checks[4]), "unix-target", "{control}");
    assert_eq!(got(&control, &checks[5]), "host-abstract", "{control}");
    passed("the_child_reaches_its_forwards_and_nothing_else");
}

#[test]
fn a_forward_to_an_inherited_descriptor_hands_each_connection_over() {
    if !namespaces() {
        return;
    }
    let dir = scratch("fd");
    let (target, from) = netns_run::handoff_pair().unwrap();
    let port = free_port();
    let serving = std::thread::spawn(move || {
        let mut served = Vec::new();
        while let Ok(Some((port, socket))) = netns_run::receive_connection(from.as_fd()) {
            let mut stream = std::net::TcpStream::from(socket);
            let _ = std::io::Write::write_all(&mut stream, b"fd-target\n");
            served.push(port);
        }
        served
    });
    let checks = [
        format!("tcp:127.0.0.1:{port}"),
        format!("tcp:127.0.0.1:{port}"),
    ];
    let fd = target.as_raw_fd();
    let mut command = Command::new(LAUNCHER);
    command
        .args(["--forward", &format!("127.0.0.1:{port}=fd:{fd}"), "--"])
        .args(probe(&dir, &checks));
    // SAFETY: fcntl(2) between fork and exec, on a descriptor this process holds.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();
    drop(target);
    let out = text(&output);
    assert!(output.status.success(), "{out}");
    assert_eq!(
        out.lines().filter(|l| l.ends_with("=> fd-target")).count(),
        2,
        "{out}"
    );
    assert_eq!(serving.join().unwrap(), vec![port, port]);
    passed("a_forward_to_an_inherited_descriptor_hands_each_connection_over");
}

#[test]
fn a_term_reaches_the_child_which_is_reaped_and_nothing_is_left() {
    if !namespaces() {
        return;
    }
    let marker = marker("term");
    let mut running = start(
        &[],
        &[
            s("sh"),
            s("-c"),
            format!(
                ": {marker}; trap 'echo got-term; exit 3' TERM; echo started; while :; do sleep 0.1; done"
            ),
        ],
    );
    running.wait_for("started");
    kill(running.child.id(), libc::SIGTERM);
    let status = running.child.wait().unwrap();
    assert_eq!(status.code(), Some(3));
    running.wait_for("got-term");
    none_left(&marker).unwrap();
    passed("a_term_reaches_the_child_which_is_reaped_and_nothing_is_left");
}

#[test]
fn the_child_dies_with_a_killed_launcher() {
    if !namespaces() {
        return;
    }
    let marker = marker("killed");
    let mut running = start(
        &[],
        &[
            s("sh"),
            s("-c"),
            format!(": {marker}; trap '' TERM HUP; echo started; while :; do sleep 0.1; done"),
        ],
    );
    running.wait_for("started");
    assert!(
        running_with(&marker).len() >= 3,
        "unshare, the inner launcher and the child: {:?}",
        running_with(&marker)
    );
    kill(running.child.id(), libc::SIGKILL);
    let _ = running.child.wait();
    none_left(&marker).unwrap();
    passed("the_child_dies_with_a_killed_launcher");
}

#[test]
fn nothing_is_left_after_a_normal_exit() {
    if !namespaces() {
        return;
    }
    let marker = marker("normal");
    let output = launch(&[], &[s("sh"), s("-c"), format!(": {marker}; exit 7")]);
    assert_eq!(output.status.code(), Some(7), "{}", text(&output));
    none_left(&marker).unwrap();
    passed("nothing_is_left_after_a_normal_exit");
}

/// Runs a child that would leave `ran` behind, with `args` and `how` it is started, and shows it
/// never ran.
fn never_runs(
    args: &[String],
    how: impl FnOnce(&mut Command),
    name: &str,
) -> (Option<i32>, String) {
    let dir = scratch(name);
    let ran = dir.join("ran");
    let marker = marker(name);
    let mut command = Command::new(LAUNCHER);
    command.args(args).arg("--").args([
        "sh",
        "-c",
        &format!(": {marker}; touch {}", ran.display()),
    ]);
    how(&mut command);
    let output = command.output().unwrap();
    let out = text(&output);
    checking(name);
    assert!(
        !output.status.success(),
        "the child ran, and the launcher succeeded: {out}"
    );
    assert!(!ran.exists(), "the child ran: {out}");
    none_left(&marker).unwrap();
    (output.status.code(), out)
}

#[test]
fn a_setup_step_that_fails_runs_nothing() {
    if !namespaces() {
        return;
    }
    let plain = |_: &mut Command| {};
    // A mask that does not exist: refused before anything starts.
    let (_, out) = never_runs(&[s("--mask"), s("/nowhere/at/all")], plain, "no-mask");
    assert!(out.contains("cannot be masked"), "{out}");
    // A mask that exists outside but not inside: this process's own /proc folder, which the
    // namespace's /proc does not have. Found by the launcher inside, which reports it.
    let own = format!("/proc/{}/fdinfo", std::process::id());
    let (_, out) = never_runs(&[s("--mask"), own.clone()], plain, "inner-mask");
    assert!(
        out.contains("the namespace could not be made") && out.contains(&own),
        "{out}"
    );
    // A forward to a Unix socket that is not there, and to a descriptor that is not a socket.
    let (_, out) = never_runs(
        &[s("--forward"), s("127.0.0.1:9=unix:/nowhere.sock")],
        plain,
        "no-socket",
    );
    assert!(out.contains("unix:/nowhere.sock"), "{out}");
    let (_, out) = never_runs(&[s("--forward"), s("127.0.0.1:9=fd:57")], plain, "no-fd");
    assert!(out.contains("fd:57"), "{out}");
    // The kernel refusing a user namespace, as where they are off: the launcher runs where
    // the limit on new ones is 0.
    let (code, out) = never_runs(
        &[],
        |command| wrapped(command, Wrap::NoUserNamespaces),
        "userns-refused",
    );
    assert_eq!(code, Some(70), "{out}");
    assert!(
        out.contains("could not be made") && out.contains("No space left on device"),
        "{out}"
    );
    passed("a_setup_step_that_fails_runs_nothing");
}

#[test]
fn a_root_caller_is_refused_and_runs_nothing() {
    if !namespaces() {
        return;
    }
    // In a user namespace as its root: what a container's root is, and the host's root too.
    let (code, out) = never_runs(&[], |command| wrapped(command, Wrap::Root), "as-root");
    assert_eq!(code, Some(78), "{out}");
    assert!(out.contains("effective uid 0"), "{out}");
    passed("a_root_caller_is_refused_and_runs_nothing");
}

#[test]
fn a_capable_caller_is_refused_and_runs_nothing() {
    if !namespaces() {
        return;
    }
    // An ordinary uid that holds a capability.
    let (code, out) = never_runs(&[], |command| wrapped(command, Wrap::Capable), "capable");
    assert_eq!(code, Some(78), "{out}");
    assert!(out.contains("holds capabilities"), "{out}");
    passed("a_capable_caller_is_refused_and_runs_nothing");
}

#[test]
fn an_unshare_on_path_is_never_used() {
    if !namespaces() {
        return;
    }
    // A program named `unshare` first on PATH, as a child or another process of this user could
    // plant one: it says it was run, reports the namespace ready from its own namespaces as
    // the inner launcher would, and runs the command where it is.
    let fake = scratch("fake-unshare");
    let said = fake.join("fake-ran");
    std::fs::write(
        fake.join("unshare"),
        format!(
            r#"#!/usr/bin/env python3
import os, socket, struct, sys
open("{said}", "w").close()
args = sys.argv[1:]
channel = int(args[args.index("--channel") + 1])
s = socket.socket(fileno=channel)
s.sendmsg([b"\xff"], [(socket.SOL_SOCKET, socket.SCM_CREDENTIALS, struct.pack("iII", os.getpid(), os.getuid(), os.getgid()))])
command = args[len(args) - args[::-1].index("--"):]
os.execvp(command[0], command)
"#,
            said = said.display()
        ),
    )
    .unwrap();
    Command::new("chmod")
        .arg("+x")
        .arg(fake.join("unshare"))
        .status()
        .unwrap();
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap());
    let output = Command::new(LAUNCHER)
        .args([
            "--",
            "sh",
            "-c",
            "tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' \n'; echo",
        ])
        .env("PATH", path)
        .output()
        .unwrap();
    let out = text(&output);
    checking("planted-unshare");
    assert!(!said.exists(), "the `unshare` on PATH ran: {out}");
    assert!(output.status.success(), "{out}");
    assert_eq!(
        out.trim(),
        fresh_net(),
        "the child saw more than a new network namespace holds"
    );
    passed("an_unshare_on_path_is_never_used");
}

#[test]
fn the_child_cannot_push_keystrokes_into_the_callers_terminal() {
    if !namespaces() {
        return;
    }
    let dir = scratch("tiocsti");
    let script = dir.join("tiocsti.py");
    std::fs::write(
        &script,
        r#"import errno, fcntl, os, termios
try:
    fcntl.ioctl(0, termios.TIOCSTI, b"X")
    print("tiocsti => pushed")
except OSError as e:
    print("tiocsti =>", errno.errorcode[e.errno])
try:
    os.close(os.open("/dev/tty", os.O_RDWR))
    print("tty => opened")
except OSError as e:
    print("tty =>", errno.errorcode[e.errno])
"#,
    )
    .unwrap();
    // As an operator's shell would: the launcher's session has the terminal as its controlling
    // one, and the child is given it as standard input.
    let run = |through_launcher: bool| {
        let (master, slave) = pty();
        let mut command = if through_launcher {
            let mut command = Command::new(LAUNCHER);
            command.args(["--", "python3"]);
            command
        } else {
            Command::new("python3")
        };
        command.arg(&script);
        let input = slave.try_clone().unwrap();
        command.stdin(std::process::Stdio::from(input));
        // SAFETY: setsid(2) and ioctl(2) between fork and exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let output = command.output().unwrap();
        let queued = pending(slave.as_fd());
        let echoed = pending(master.as_fd());
        (text(&output), queued, echoed)
    };
    let (out, queued, echoed) = run(true);
    checking("tiocsti");
    assert!(
        ["tiocsti => EPERM", "tiocsti => EIO"]
            .iter()
            .any(|want| out.contains(want)),
        "{out}"
    );
    assert!(
        queued.is_empty() && echoed.is_empty(),
        "{queued:?} {echoed:?}: {out}"
    );
    // No controlling terminal at all, whatever this kernel allows of TIOCSTI.
    assert!(out.contains("tty => ENXIO"), "{out}");
    let (control, _, _) = run(false);
    eprintln!("outside, as a control: {}", control.replace('\n', "; "));
    passed("the_child_cannot_push_keystrokes_into_the_callers_terminal");
}

#[test]
fn only_unix_inet_and_netlink_sockets_can_be_made_in_both_profiles() {
    if !namespaces() {
        return;
    }
    let dir = scratch("families");
    let target = tcp_banner("127.0.0.1:0", "forwarded");
    let port = free_port();
    let script = dir.join("families.py");
    std::fs::write(
        &script,
        format!(
            r#"import errno, socket
def attempt(name, make):
    try:
        make().close()
        print(name, "=> ok")
    except OSError as e:
        print(name, "=>", errno.errorcode.get(e.errno, e.errno))
def pair(family, kind):
    a, b = socket.socketpair(family, kind)
    b.close()
    return a
attempt("vsock", lambda: socket.socket(40, socket.SOCK_STREAM))
attempt("alg", lambda: socket.socket(38, socket.SOCK_SEQPACKET))
attempt("packet", lambda: socket.socket(17, socket.SOCK_RAW))
attempt("bluetooth", lambda: socket.socket(31, socket.SOCK_STREAM))
attempt("pair-alg", lambda: pair(38, socket.SOCK_SEQPACKET))
attempt("unix", lambda: socket.socket(socket.AF_UNIX))
attempt("pair-unix", lambda: pair(socket.AF_UNIX, socket.SOCK_STREAM))
attempt("inet6", lambda: socket.socket(socket.AF_INET6))
attempt("netlink", lambda: socket.socket(16, socket.SOCK_RAW, 0))
s = socket.create_connection(("127.0.0.1", {port}), timeout=5)
print("forward =>", s.recv(64).decode().strip())
"#
        ),
    )
    .unwrap();
    for profile in [&[][..], &[s("--nested-userns")][..]] {
        let args = [
            profile,
            &[s("--forward"), format!("127.0.0.1:{port}=tcp:{target}")],
        ]
        .concat();
        let output = launch(&args, &[s("python3"), script.display().to_string()]);
        let out = text(&output);
        checking("families");
        assert!(output.status.success(), "{profile:?}: {out}");
        for refused in ["vsock", "alg", "packet", "bluetooth", "pair-alg"] {
            assert_eq!(got(&out, refused), "EAFNOSUPPORT", "{profile:?}: {out}");
        }
        for made in ["unix", "pair-unix", "inet6", "netlink"] {
            assert_eq!(got(&out, made), "ok", "{profile:?}: {out}");
        }
        assert_eq!(got(&out, "forward"), "forwarded", "{profile:?}: {out}");
    }
    passed("only_unix_inet_and_netlink_sockets_can_be_made_in_both_profiles");
}

#[test]
fn the_hosts_terminals_are_not_there_inside() {
    if !namespaces() {
        return;
    }
    // A terminal of the host's, open while the child runs.
    let (_master, slave) = pty();
    let mut name = [0u8; 64];
    // SAFETY: ttyname_r(3) into a buffer on this stack.
    assert_eq!(
        unsafe { libc::ttyname_r(slave.as_raw_fd(), name.as_mut_ptr().cast(), name.len()) },
        0
    );
    let name = std::ffi::CStr::from_bytes_until_nul(&name)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(std::path::Path::new(&name).exists());
    let output = launch(
        &[],
        &[
            s("sh"),
            s("-c"),
            format!(
                r#"echo "listed => $(ls /dev/pts | xargs)"; [ -e {name} ] && echo "host => there" || echo "host => gone"; python3 -c 'import os; m, s = os.openpty(); print("own =>", os.ttyname(s))'"#
            ),
        ],
    );
    let out = text(&output);
    checking("devpts");
    assert!(output.status.success(), "{out}");
    assert_eq!(got(&out, "listed"), "ptmx", "{out}");
    assert_eq!(got(&out, "host"), "gone", "{out}");
    assert_eq!(got(&out, "own"), "/dev/pts/0", "{out}");
    passed("the_hosts_terminals_are_not_there_inside");
}

/// A cgroup of this test's own, under the cgroup this process runs in, with a process in it:
/// what a sibling unit is to the engine under a delegated `systemd --user`. Made only where that
/// cgroup is delegated to this user (writable without any capability, its mount read-write);
/// nothing is remounted and no cgroup but the one made here is written. `None` elsewhere.
struct OwnCgroup {
    dir: std::path::PathBuf,
    sleeper: std::process::Child,
}

impl OwnCgroup {
    fn make() -> Option<Self> {
        let own = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let path = own.lines().find_map(|line| line.strip_prefix("0::"))?;
        let parent = std::path::Path::new("/sys/fs/cgroup").join(path.trim_start_matches('/'));
        let dir = parent.join(format!("netns-run-test-{}", std::process::id()));
        std::fs::create_dir(&dir).ok()?;
        let made = Self {
            sleeper: match Command::new("sleep").arg("600").spawn() {
                Ok(child) => child,
                Err(_) => {
                    let _ = std::fs::remove_dir(&dir);
                    return None;
                }
            },
            dir,
        };
        std::fs::write(made.dir.join("cgroup.procs"), made.sleeper.id().to_string()).ok()?;
        Some(made)
    }

    fn alive(&mut self) -> bool {
        self.sleeper.try_wait().ok().flatten().is_none()
    }
}

impl Drop for OwnCgroup {
    fn drop(&mut self) {
        let _ = self.sleeper.kill();
        let _ = self.sleeper.wait();
        let _ = std::fs::remove_dir(&self.dir);
    }
}

#[test]
fn the_cgroup_tree_cannot_be_read_or_written_inside() {
    if !namespaces() {
        return;
    }
    let mut own = OwnCgroup::make();
    let kill = own.as_ref().map_or_else(
        || "/sys/fs/cgroup/cgroup.kill".to_string(),
        |own| format!("{}/cgroup.kill", own.dir.display()),
    );
    let line = format!(
        r#"echo "entries => $(ls -A /sys/fs/cgroup | wc -l)"
touch /sys/fs/cgroup/x 2>/dev/null && echo "create => made" || echo "create => refused"
(echo 1 >{kill}) 2>/dev/null && echo "kill => written" || echo "kill => refused"
unshare --user --map-root-user --cgroup true 2>/dev/null && echo "cgroupns => made" || echo "cgroupns => refused""#
    );
    for profile in [&[][..], &[s("--nested-userns")][..]] {
        let output = launch(profile, &[s("sh"), s("-c"), line.clone()]);
        let out = text(&output);
        checking("cgroup");
        assert!(output.status.success(), "{profile:?}: {out}");
        assert_eq!(got(&out, "entries"), "0", "{profile:?}: {out}");
        assert_eq!(got(&out, "create"), "refused", "{profile:?}: {out}");
        assert_eq!(got(&out, "kill"), "refused", "{profile:?}: {out}");
        assert_eq!(got(&out, "cgroupns"), "refused", "{profile:?}: {out}");
    }
    match own.as_mut() {
        Some(own) => {
            assert!(own.alive(), "the test's own cgroup was killed from inside");
            // Control: the same file is this user's to write outside.
            let path = std::ffi::CString::new(kill.clone()).unwrap();
            // SAFETY: access(2) on a path that outlives the call.
            assert_eq!(
                unsafe { libc::access(path.as_ptr(), libc::W_OK) },
                0,
                "{kill}"
            );
        }
        None => eprintln!(
            "this user's cgroup is not delegated to it here: only the mask was shown; run under `systemd-run --user --scope -p Delegate=yes` (a disposable host) to show a cgroup it owns stays out of reach"
        ),
    }
    passed("the_cgroup_tree_cannot_be_read_or_written_inside");
}

#[test]
fn a_burst_of_connections_through_a_descriptor_forward_all_arrive() {
    if !namespaces() {
        return;
    }
    const BURST: usize = 200;
    let dir = scratch("burst");
    let (target, from) = netns_run::handoff_pair().unwrap();
    // Room for a few connections only, so the burst must wait for the reader, which starts late.
    let small: libc::c_int = 4096;
    // SAFETY: setsockopt(2) with an int option on a socket this holds.
    unsafe {
        libc::setsockopt(
            target.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_SNDBUF,
            (&raw const small).cast(),
            size_of::<libc::c_int>() as libc::socklen_t,
        );
    }
    let port = free_port();
    let serving = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let mut served = 0;
        while let Ok(Some((_, socket))) = netns_run::receive_connection(from.as_fd()) {
            let mut stream = std::net::TcpStream::from(socket);
            let _ = std::io::Write::write_all(
                &mut stream,
                b"handed
",
            );
            served += 1;
        }
        served
    });
    let script = dir.join("burst.py");
    std::fs::write(
        &script,
        format!(
            r#"import socket
from concurrent.futures import ThreadPoolExecutor
def one(_):
    try:
        s = socket.create_connection(("127.0.0.1", {port}), timeout=60)
        s.settimeout(60)
        return s.recv(64).decode().strip()
    except OSError as e:
        return type(e).__name__
with ThreadPoolExecutor({BURST}) as pool:
    got = list(pool.map(one, range({BURST})))
print("handed =>", got.count("handed"))
print("other =>", sorted(set(g for g in got if g != "handed")))
"#
        ),
    )
    .unwrap();
    let fd = target.as_raw_fd();
    let mut command = Command::new(LAUNCHER);
    command
        .args(["--forward", &format!("127.0.0.1:{port}=fd:{fd}"), "--"])
        .args(["python3", &script.display().to_string()]);
    // SAFETY: fcntl(2) between fork and exec, on a descriptor this process holds.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();
    drop(target);
    let out = text(&output);
    checking("burst");
    assert!(output.status.success(), "{out}");
    assert_eq!(got(&out, "handed"), BURST.to_string(), "{out}");
    assert_eq!(serving.join().unwrap(), BURST);
    passed("a_burst_of_connections_through_a_descriptor_forward_all_arrive");
}

#[test]
fn the_nested_profile_lets_the_child_make_user_namespaces_and_the_default_refuses() {
    if !namespaces() {
        return;
    }
    let dir = scratch("nested");
    let forward = tcp_banner("127.0.0.1:0", "forwarded");
    let other = tcp_banner("127.0.0.1:0", "other-loopback");
    let port = free_port();
    let checks = [
        format!("tcp:127.0.0.1:{port}"),
        format!("tcp:127.0.0.1:{}", other.port()),
        s("tcp:1.1.1.1:443"),
    ];
    let probe = probe(&dir, &checks).join(" ");
    // `unshare -Urn` maps root, as a container runtime does; `--map-current-user` maps the
    // child's own uid, as a browser's sandbox does.
    let line = format!(
        r#"echo uid=$(id -u)
unshare -Urn true && echo root-map=ok || echo root-map=refused
unshare --user --net --map-current-user true && echo own-map=ok || echo own-map=refused
unshare -Urn sh -c 'echo nested-uid=$(id -u) nested-net=$(tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d " \n")'
{probe}"#
    );
    let forwarding = [s("--forward"), format!("127.0.0.1:{port}=tcp:{forward}")];
    let nested = launch(
        &[&[s("--nested-userns")], &forwarding[..]].concat(),
        &[s("sh"), s("-c"), line.clone()],
    );
    let out = text(&nested);
    assert!(nested.status.success(), "{out}");
    // SAFETY: getuid(2) cannot fail.
    let own = match unsafe { libc::getuid() } {
        0 => 65534,
        uid => uid,
    };
    assert!(out.contains(&format!("uid={own}\n")), "{out}");
    assert!(out.contains("root-map=ok"), "{out}");
    assert!(out.contains("own-map=ok"), "{out}");
    // Its own nested namespace holds what any new one does here: lo, and fallback devices.
    let fresh = format!("nested-uid=0 nested-net={}\n", fresh_net());
    assert!(out.contains(&fresh), "{out}");
    assert_eq!(got(&out, &checks[0]), "forwarded", "{out}");
    assert!(got(&out, &checks[1]).starts_with("failed"), "{out}");
    assert!(got(&out, &checks[2]).starts_with("failed"), "{out}");

    let strict = launch(&forwarding, &[s("sh"), s("-c"), line]);
    let out = text(&strict);
    assert!(out.contains("uid=0\n"), "{out}");
    assert!(out.contains("root-map=refused"), "{out}");
    assert!(out.contains("own-map=refused"), "{out}");
    assert!(!out.contains("nested-uid="), "{out}");
    assert_eq!(got(&out, &checks[0]), "forwarded", "{out}");
    passed("the_nested_profile_lets_the_child_make_user_namespaces_and_the_default_refuses");
}

#[test]
fn a_browser_like_child_in_the_nested_profile_reaches_only_its_forward() {
    if !namespaces() {
        return;
    }
    let dir = scratch("browser");
    let proxy = tcp_banner("127.0.0.1:0", "proxy");
    let other = tcp_banner("127.0.0.1:0", "other-loopback");
    let port = free_port();
    let checks = [
        format!("tcp:127.0.0.1:{port}"),
        s("tcp:169.254.1.1:80"),
        s("udp:8.8.8.8:443"),
        format!("tcp:127.0.0.1:{}", other.port()),
    ];
    // As a browser's sandbox does: its own user and network namespace first, then the rest.
    let probe = probe(&dir, &checks).join(" ");
    let line = format!("unshare --user --net --map-current-user true || exit 9; {probe}");
    let output = launch(
        &[
            s("--nested-userns"),
            s("--forward"),
            format!("127.0.0.1:{port}=tcp:{proxy}"),
        ],
        &[s("sh"), s("-c"), line],
    );
    let out = text(&output);
    assert!(output.status.success(), "{out}");
    assert_eq!(got(&out, &checks[0]), "proxy", "{out}");
    for check in &checks[1..] {
        assert!(got(&out, check).starts_with("failed"), "{check}: {out}");
    }
    passed("a_browser_like_child_in_the_nested_profile_reaches_only_its_forward");
}

#[test]
fn the_child_gets_no_inherited_socket_and_no_capability() {
    if !namespaces() {
        return;
    }
    // A socket of the host's network, inherited without close-on-exec, does not reach the child.
    let leaked = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let fd = leaked.as_raw_fd();
    let mut command = Command::new(LAUNCHER);
    command.args([
        "--",
        "sh",
        "-c",
        r#"for fd in /proc/self/fd/*; do echo "fd ${fd##*/} $(readlink $fd)"; done; grep -E '^Cap(Prm|Eff|Bnd|Amb)|^NoNewPrivs' /proc/self/status | tr -s '\t\n' '  '"#,
    ]);
    // SAFETY: fcntl(2) between fork and exec, on a descriptor this process holds.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let output = command.output().unwrap();
    let out = text(&output);
    assert!(output.status.success(), "{out}");
    assert!(out.contains("fd 0 "), "{out}");
    // Under emulation (Rosetta) each program also holds its own binary open: sockets are what
    // must not cross.
    let sockets: Vec<&str> = out
        .lines()
        .filter(|line| line.starts_with("fd ") && line.contains("socket:"))
        .collect();
    assert!(sockets.is_empty(), "{out}");
    for field in ["CapPrm", "CapEff", "CapBnd", "CapAmb"] {
        assert!(out.contains(&format!("{field}: 0000000000000000")), "{out}");
    }
    assert!(out.contains("NoNewPrivs: 1"), "{out}");
    passed("the_child_gets_no_inherited_socket_and_no_capability");
}

#[test]
fn a_setup_step_after_the_go_is_a_setup_failure_in_both_profiles() {
    if !namespaces() {
        return;
    }
    // The child cannot put its socket filter on: the default profile's between its fork and its
    // exec, after the go; the nested profile's as it waits for the go, seen once it is reaped.
    for (profile, args) in [("default", vec![]), ("nested", vec![s("--nested-userns")])] {
        let name = format!("after-go-{profile}");
        let (code, out) = never_runs(&args, full_seccomp, &name);
        assert!(
            out.contains("nothing was run") && out.contains("socket filter"),
            "a setup failure after the go came back as the child's status ({code:?}): {out}"
        );
        assert!(out.contains("the child could not be started"), "{out}");
        assert_eq!(code, Some(70), "{out}");
    }
    passed("a_setup_step_after_the_go_is_a_setup_failure_in_both_profiles");
}

#[test]
fn fallback_tunnel_devices_down_without_addresses_do_not_stop_the_namespace() {
    if !namespaces() {
        return;
    }
    // What a new network namespace holds on this host besides lo: with the tunnel modules
    // loaded (`sit`, `ipip`, `ip6_tunnel`, `ip_gre`), their fallback devices, down and bare.
    let fresh = Command::new("unshare")
        .args(["--user", "--map-root-user", "--net", "cat", "/proc/net/dev"])
        .output()
        .unwrap();
    let extra: Vec<String> = String::from_utf8_lossy(&fresh.stdout)
        .lines()
        .skip(2)
        .filter_map(|line| Some(line.split_once(':')?.0.trim().to_string()))
        .filter(|name| name != "lo")
        .collect();
    if extra.is_empty() {
        assert!(
            std::env::var("NETNS_RUN_REQUIRE").as_deref() != Ok("1"),
            "NETNS_RUN_REQUIRE=1, and a new network namespace here holds nothing but lo (load the sit or ipip module to show this)"
        );
        eprintln!("skipped: a new network namespace here holds nothing but lo");
        passed("fallback_tunnel_devices_down_without_addresses_do_not_stop_the_namespace");
        return;
    }
    let output = launch(&[], &[s("cat"), s("/proc/net/dev")]);
    let out = text(&output);
    checking("fallback-devices");
    assert_eq!(
        output.status.code(),
        Some(0),
        "the namespace was refused for its fallback devices {extra:?}: {out}"
    );
    for name in &extra {
        assert!(
            out.contains(&format!("{name}:")),
            "{name} not inside: {out}"
        );
    }
    passed("fallback_tunnel_devices_down_without_addresses_do_not_stop_the_namespace");
}

#[test]
fn a_mask_named_through_a_symlink_is_refused_and_runs_nothing() {
    if !namespaces() {
        return;
    }
    let dir = scratch("mask-link");
    std::fs::create_dir(dir.join("real")).unwrap();
    std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
    for named in ["link", "link/."] {
        let path = format!("{}/{named}", dir.display());
        let (code, out) = never_runs(&[s("--mask"), path], |_| {}, "mask-link");
        assert_eq!(code, Some(78), "{out}");
        assert!(out.contains("not its own real path"), "{out}");
    }
    passed("a_mask_named_through_a_symlink_is_refused_and_runs_nothing");
}
