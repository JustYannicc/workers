//! What the Linux tests share: the launcher binary, a probe the child runs, servers on the host
//! side, and a look for processes left behind.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const LAUNCHER: &str = env!("CARGO_BIN_EXE_netns-run");

/// The probe the child runs: each argument is a check, each line of output `<check> => <what it
/// got>`. `tcp:HOST:PORT` reads the first line the server sends; `udp:HOST:PORT` sends one
/// datagram; `unix:PATH`, `abstract:NAME`; `dns:NAME` resolves.
const PROBE: &str = r#"
import socket, sys
def attempt(check):
    kind, _, rest = check.partition(":")
    try:
        if kind == "tcp":
            host, _, port = rest.rpartition(":")
            s = socket.create_connection((host.strip("[]"), int(port)), timeout=3)
            return s.recv(64).decode().strip() or "connected"
        if kind == "udp":
            host, _, port = rest.rpartition(":")
            s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
            s.sendto(b"quic-like", (host, int(port)))
            return "sent"
        if kind in ("unix", "abstract"):
            s = socket.socket(socket.AF_UNIX)
            s.settimeout(3)
            s.connect(rest if kind == "unix" else "\0" + rest)
            return s.recv(64).decode().strip() or "connected"
        if kind == "dns":
            return "resolved " + socket.getaddrinfo(rest, 80)[0][4][0]
    except OSError as e:
        return "failed " + type(e).__name__
    except Exception as e:
        return "failed " + type(e).__name__
    return "unknown check"
for check in sys.argv[1:]:
    print(check, "=>", attempt(check), flush=True)
"#;

/// Whether this host lets an unprivileged process make the namespaces. When it does not, the
/// tests that need them say so and pass, unless `NETNS_RUN_REQUIRE=1` (as the container proof
/// sets), when they fail.
pub fn namespaces() -> bool {
    let works = Command::new("unshare")
        .args([
            "--user",
            "--map-root-user",
            "--net",
            "--mount",
            "--pid",
            "--fork",
            "--mount-proc",
            "true",
        ])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !works {
        assert!(
            std::env::var("NETNS_RUN_REQUIRE").as_deref() != Ok("1"),
            "NETNS_RUN_REQUIRE=1, and this host refuses unprivileged user namespaces"
        );
        eprintln!("skipped: this host refuses unprivileged user namespaces");
    }
    works
}

/// The interfaces a new network namespace holds on this host, their names run together as
/// `tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' \n'` prints them: `lo`, and the fallback
/// devices of any tunnel module loaded (`sit0`, `tunl0`, …), which are down with no address.
pub fn fresh_net() -> String {
    let output = Command::new("unshare")
        .args(["--user", "--map-root-user", "--net", "sh", "-c"])
        .arg("tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' \n'")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "a new network namespace could not be made"
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A folder of the test's own, outside every built-in mask.
pub fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("netns-run-{}-{name}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // By its real path: a mask is refused when it is named through a symlink.
    dir.canonicalize().unwrap()
}

/// Writes the probe into `dir` and returns the argv that runs it with `checks`.
pub fn probe(dir: &Path, checks: &[String]) -> Vec<String> {
    let path = dir.join("probe.py");
    std::fs::write(&path, PROBE).unwrap();
    let mut argv = vec!["python3".to_string(), path.display().to_string()];
    argv.extend(checks.iter().cloned());
    argv
}

/// What the probe got for `check`.
pub fn got<'a>(output: &'a str, check: &str) -> &'a str {
    output
        .lines()
        .find_map(|line| line.strip_prefix(check)?.strip_prefix(" => "))
        .unwrap_or_else(|| panic!("no line for {check} in:\n{output}"))
}

/// A TCP server on `address` that greets each connection with `banner`.
pub fn tcp_banner(address: &str, banner: &'static str) -> SocketAddr {
    let listener = TcpListener::bind(address).unwrap();
    let local = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = writeln!(stream, "{banner}");
        }
    });
    local
}

/// A Unix server at `path` that greets each connection with `banner`.
pub fn unix_banner(path: &Path, banner: &'static str) {
    let listener = UnixListener::bind(path).unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = writeln!(stream, "{banner}");
        }
    });
}

/// A Unix server on the abstract name `name` (of the host's network namespace).
pub fn abstract_banner(name: &str, banner: &'static str) {
    use std::os::linux::net::SocketAddrExt;
    let address = std::os::unix::net::SocketAddr::from_abstract_name(name).unwrap();
    let listener = UnixListener::bind_addr(&address).unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = writeln!(stream, "{banner}");
        }
    });
}

/// This host's own address on its way out (no packet is sent), when it has one.
pub fn host_address() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// A port nothing listens on, on the host's loopback.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The launcher with `args`, then `--`, then `argv`, run to the end.
pub fn launch(args: &[String], argv: &[String]) -> Output {
    Command::new(LAUNCHER)
        .args(args)
        .arg("--")
        .args(argv)
        .output()
        .unwrap()
}

/// The launcher started in the background, its standard output and error read into lines.
pub struct Running {
    pub child: Child,
    pub lines: std::sync::mpsc::Receiver<String>,
}

pub fn start(args: &[String], argv: &[String]) -> Running {
    let mut child = Command::new(LAUNCHER)
        .args(args)
        .arg("--")
        .args(argv)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let out = child.stdout.take().unwrap();
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let _ = send.send(line);
        }
    });
    Running { child, lines }
}

impl Running {
    /// Waits up to 20 s for a line of output equal to `want`.
    pub fn wait_for(&self, want: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(line) if line == want => return,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        panic!("no `{want}` from the child");
    }
}

/// Sends `signal` to `pid`.
pub fn kill(pid: u32, signal: libc::c_int) {
    // SAFETY: kill(2) on a positive pid.
    assert_eq!(unsafe { libc::kill(pid as libc::pid_t, signal) }, 0);
}

/// The processes whose command line holds `marker`, as `pid: command line`.
pub fn running_with(marker: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").unwrap().flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == std::process::id() {
            continue;
        }
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if cmdline.contains(marker) {
            found.push(format!("{pid}: {cmdline}"));
        }
    }
    found
}

/// Waits up to 5 s for no process to hold `marker`, and says which are left otherwise.
pub fn none_left(marker: &str) -> Result<(), Vec<String>> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let left = running_with(marker);
        if left.is_empty() {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(left);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A word only this test's processes carry.
pub fn marker(name: &str) -> String {
    format!("netns-run-marker-{}-{name}", std::process::id())
}

/// Where a command runs from: a user namespace the test makes for it first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    /// As root: this uid mapped to 0, as in a container whose root is an ordinary user outside.
    Root,
    /// As this uid, with `CAP_NET_BIND_SERVICE` kept through the exec as an ambient capability.
    Capable,
    /// As this uid, where no user namespace can be made any more (its limit is 0), as on a host
    /// where they are off.
    NoUserNamespaces,
}

/// Writes `data` to `path`, between fork and exec.
fn write_proc(path: &std::ffi::CStr, data: &[u8]) -> std::io::Result<()> {
    // SAFETY: open(2), write(2) and close(2) on a static path and a buffer that outlives them.
    unsafe {
        let fd = libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let written = libc::write(fd, data.as_ptr().cast(), data.len());
        let failed = (written != data.len() as isize).then(std::io::Error::last_os_error);
        libc::close(fd);
        failed.map_or(Ok(()), Err)
    }
}

/// Makes `command` start in a user namespace of its own, as `wrap` says.
pub fn wrapped(command: &mut Command, wrap: Wrap) {
    use std::os::unix::process::CommandExt;
    // SAFETY: geteuid(2) and getegid(2) cannot fail.
    let (uid, gid) = unsafe { (libc::geteuid(), libc::getegid()) };
    let inside = if wrap == Wrap::Root { 0 } else { uid };
    let inside_gid = if wrap == Wrap::Root { 0 } else { gid };
    let uid_map = format!("{inside} {uid} 1\n").into_bytes();
    let gid_map = format!("{inside_gid} {gid} 1\n").into_bytes();
    // SAFETY: only system calls on buffers made before the fork.
    unsafe {
        command.pre_exec(move || {
            if libc::unshare(libc::CLONE_NEWUSER) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            write_proc(c"/proc/self/setgroups", b"deny")?;
            write_proc(c"/proc/self/uid_map", &uid_map)?;
            write_proc(c"/proc/self/gid_map", &gid_map)?;
            match wrap {
                Wrap::Root => {}
                Wrap::NoUserNamespaces => {
                    write_proc(c"/proc/sys/user/max_user_namespaces", b"0")?;
                }
                Wrap::Capable => {
                    #[repr(C)]
                    struct Header {
                        version: u32,
                        pid: libc::c_int,
                    }
                    #[repr(C)]
                    #[derive(Clone, Copy)]
                    struct Data {
                        effective: u32,
                        permitted: u32,
                        inheritable: u32,
                    }
                    let header = Header {
                        version: 0x2008_0522,
                        pid: 0,
                    };
                    let mut data = [Data {
                        effective: 0,
                        permitted: 0,
                        inheritable: 0,
                    }; 2];
                    let bind: u32 = 10; // CAP_NET_BIND_SERVICE
                    if libc::syscall(libc::SYS_capget, &raw const header, data.as_mut_ptr()) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    data[0].inheritable |= 1 << bind;
                    if libc::syscall(libc::SYS_capset, &raw const header, data.as_ptr()) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    let raise = libc::PR_CAP_AMBIENT_RAISE as libc::c_ulong;
                    if libc::prctl(libc::PR_CAP_AMBIENT, raise, libc::c_ulong::from(bind), 0, 0)
                        != 0
                    {
                        return Err(std::io::Error::last_os_error());
                    }
                }
            }
            Ok(())
        });
    }
}

/// Makes `command` start with seccomp filters (each allowing everything) that fill the
/// instructions the kernel lets one process's filters hold together, so that no further filter
/// can be added: the launcher's child then fails to put its own socket filter on, between its
/// fork and its exec. A real failure of a setup step after the namespace was ready, made with
/// nothing but what any process may do to itself.
pub fn full_seccomp(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // Programs of 4096, 2048, … 1 instructions, made before the fork: loads, then allow.
    let programs: Vec<Vec<libc::sock_filter>> = (0..=12)
        .map(|shift| {
            let len = 4096usize >> shift;
            let mut program = vec![
                libc::sock_filter {
                    code: 0x20, // BPF_LD | BPF_W | BPF_ABS: the system call's number
                    jt: 0,
                    jf: 0,
                    k: 0,
                };
                len - 1
            ];
            program.push(libc::sock_filter {
                code: 0x06, // BPF_RET | BPF_K
                jt: 0,
                jf: 0,
                k: 0x7fff_0000, // SECCOMP_RET_ALLOW
            });
            program
        })
        .collect();
    // SAFETY: prctl(2) with integer arguments and programs made before the fork.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            for program in &programs {
                let fprog = libc::sock_fprog {
                    len: program.len() as u16,
                    filter: program.as_ptr().cast_mut(),
                };
                // Each size as many times as it still fits, the largest first.
                while libc::prctl(
                    libc::PR_SET_SECCOMP,
                    libc::SECCOMP_MODE_FILTER,
                    &raw const fprog,
                    0,
                    0,
                ) == 0
                {}
            }
            Ok(())
        });
    }
}

/// The host pid of the launcher's half inside the namespace whose command line holds `marker`.
pub fn inner_launcher(marker: &str) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = running_with(marker)
            .iter()
            .find(|line| line.contains("__netns-run-inner"))
        {
            return found.split(':').next().unwrap().parse().unwrap();
        }
        assert!(Instant::now() < deadline, "no inner launcher for {marker}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A pseudo-terminal: its master and its slave, the slave raw (no echo, no line editing).
pub fn pty() -> (std::os::fd::OwnedFd, std::os::fd::OwnedFd) {
    use std::os::fd::FromRawFd;
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty(3) writes two descriptors, owned from here on; tcgetattr(3), cfmakeraw(3)
    // and tcsetattr(3) on the slave, into a zeroed struct.
    unsafe {
        assert_eq!(
            libc::openpty(
                &raw mut master,
                &raw mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null()
            ),
            0,
            "openpty: {}",
            std::io::Error::last_os_error()
        );
        let mut attributes: libc::termios = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(slave, &raw mut attributes), 0);
        libc::cfmakeraw(&raw mut attributes);
        assert_eq!(
            libc::tcsetattr(slave, libc::TCSANOW, &raw const attributes),
            0
        );
        (
            std::os::fd::OwnedFd::from_raw_fd(master),
            std::os::fd::OwnedFd::from_raw_fd(slave),
        )
    }
}

/// What can be read from `fd` now, without waiting.
pub fn pending(fd: std::os::fd::BorrowedFd) -> Vec<u8> {
    use std::os::fd::AsRawFd;
    let mut buffer = [0u8; 256];
    // SAFETY: fcntl(2) and read(2) on a descriptor this borrows, into a buffer on this stack.
    unsafe {
        let flags = libc::fcntl(fd.as_raw_fd(), libc::F_GETFL);
        libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK);
        let read = libc::read(fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len());
        libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags);
        buffer[..usize::try_from(read).unwrap_or(0)].to_vec()
    }
}

/// Says that a test reached the check that decides it (`what`), for the CI job that runs it
/// against an earlier version and asserts it fails there, at that check and not before.
pub fn checking(what: &str) {
    println!("netns-run-check: {what}");
}

/// Says that a test reached its end with every assertion passed; the CI job counts these, so a
/// test that returned early is noticed.
pub fn passed(test: &str) {
    println!("netns-run-passed: {test}");
}
