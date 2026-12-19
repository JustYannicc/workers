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

/// A folder of the test's own, outside every built-in mask.
pub fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("netns-run-{}-{name}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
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
