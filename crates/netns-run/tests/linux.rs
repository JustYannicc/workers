//! The namespace on Linux, through the `netns-run` binary (which links the library as any caller
//! would): what the child reaches, its forwards, signals, the child's death with the launcher,
//! leftovers, failing closed, and the nested-user-namespace profile.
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
}

/// Runs a child that would leave `ran` behind, with `args`, and shows it never ran.
fn never_runs(args: &[String], path: Option<&str>, name: &str) -> String {
    let dir = scratch(name);
    let ran = dir.join("ran");
    let marker = marker(name);
    let mut command = Command::new(LAUNCHER);
    command.args(args).arg("--").args([
        "sh",
        "-c",
        &format!(": {marker}; touch {}", ran.display()),
    ]);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let output = command.output().unwrap();
    let out = text(&output);
    assert!(!output.status.success(), "{out}");
    assert!(!ran.exists(), "the child ran: {out}");
    none_left(&marker).unwrap();
    out
}

#[test]
fn a_setup_step_that_fails_runs_nothing() {
    if !namespaces() {
        return;
    }
    // A mask that does not exist: refused before anything starts.
    let out = never_runs(&[s("--mask"), s("/nowhere/at/all")], None, "no-mask");
    assert!(out.contains("cannot be masked"), "{out}");
    // A mask that exists outside but not inside: this process's own /proc folder, which the
    // namespace's /proc does not have. Found by the launcher inside, which reports it.
    let own = format!("/proc/{}/fdinfo", std::process::id());
    let out = never_runs(&[s("--mask"), own.clone()], None, "inner-mask");
    assert!(
        out.contains("the namespace could not be made") && out.contains(&own),
        "{out}"
    );
    // A forward to a Unix socket that is not there, and to a descriptor that is not a socket.
    let out = never_runs(
        &[s("--forward"), s("127.0.0.1:9=unix:/nowhere.sock")],
        None,
        "no-socket",
    );
    assert!(out.contains("unix:/nowhere.sock"), "{out}");
    let out = never_runs(&[s("--forward"), s("127.0.0.1:9=fd:57")], None, "no-fd");
    assert!(out.contains("fd:57"), "{out}");
    // `unshare` refusing, as where user namespaces are off.
    let fake = scratch("fake-unshare");
    std::fs::write(
        fake.join("unshare"),
        "#!/bin/sh\necho 'unshare: unshare failed: Operation not permitted' >&2\nexit 1\n",
    )
    .unwrap();
    Command::new("chmod")
        .arg("+x")
        .arg(fake.join("unshare"))
        .status()
        .unwrap();
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap());
    let out = never_runs(&[], Some(&path), "unshare-refused");
    assert!(out.contains("Operation not permitted"), "{out}");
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
    assert!(out.contains("nested-uid=0 nested-net=lo\n"), "{out}");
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
}
