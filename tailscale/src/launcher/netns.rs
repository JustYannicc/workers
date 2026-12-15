//! A routed worker's namespace (Linux): a new user and network namespace, with nothing in it
//! but its own loopback. Outside, the launcher serves a unix socket per port it may reach (the
//! engine's and the route's gates); inside, it serves those ports on the namespace's loopback
//! and passes each connection across ([`super::bridge`]). Nothing else is reachable, a name
//! server included, so a program that ignores the proxy fails instead of leaving directly.
//!
//! `unshare --user --map-root-user --net --kill-child` (util-linux) makes the namespace and
//! starts this binary inside as `egress-run-inner`, which brings `lo` up, binds the ports,
//! and runs the command as its child.

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tokio::net::{TcpListener, UnixListener};

use super::process::{die_with_parent, exit_code, wait_forwarding};
use super::{EXIT_CANNOT_RUN, EXIT_NOT_FOUND, EXIT_SETUP, InnerArgs, command_for, proxy_env, say};
use crate::egress::assignments::file::Ports;

/// Where the inner launcher writes its pid, for the outer one to pass signals on to.
const INNER_PID: &str = "inner.pid";

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    // One thread: the children are started from it, and the parent-death signal they get is
    // tied to the thread that started them, which lives as long as the launcher.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

/// A folder only this user can open, for the sockets. Short: a socket's path is limited.
fn private_dir() -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    let base = if base.as_os_str().len() > 60 {
        PathBuf::from("/tmp")
    } else {
        base
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let dir = base.join(format!("iii-egress-{}-{nanos:x}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

fn socket_path(dir: &Path, port: u16) -> PathBuf {
    dir.join(format!("{port}.sock"))
}

/// Outside the namespace: serves the sockets, starts `unshare`, passes signals on to the inner
/// launcher, and exits as it does.
pub fn run_outer(
    worker: &str,
    route: &str,
    ports: Ports,
    engine: u16,
    command: &[String],
) -> ExitCode {
    let setup = |what: &str, error: std::io::Error| {
        say(&format!(
            "{what}: {error}; refusing to start {worker} unrouted"
        ));
        ExitCode::from(EXIT_SETUP)
    };
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return setup("no runtime", error),
    };
    let dir = match private_dir() {
        Ok(dir) => dir,
        Err(error) => return setup("no private folder for the namespace's sockets", error),
    };
    let code = runtime.block_on(async {
        let mut reachable = vec![engine, ports.socks5_port, ports.http_port];
        reachable.sort_unstable();
        reachable.dedup();
        for &port in &reachable {
            match UnixListener::bind(socket_path(&dir, port)) {
                Ok(listener) => {
                    tokio::spawn(super::bridge::unix_to_tcp(listener, port));
                }
                Err(error) => return setup("a socket for the namespace", error),
            }
        }
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(error) => return setup("this launcher's own path", error),
        };
        let list: Vec<String> = reachable.iter().map(u16::to_string).collect();
        let mut unshare = tokio::process::Command::new("unshare");
        unshare
            .args(["--user", "--map-root-user", "--net", "--kill-child", "--"])
            .arg(exe)
            .arg("egress-run-inner")
            .arg("--sockets")
            .arg(&dir)
            .arg("--ports")
            .arg(list.join(","))
            .arg("--socks5")
            .arg(ports.socks5_port.to_string())
            .arg("--http")
            .arg(ports.http_port.to_string())
            .arg("--")
            .args(command);
        // SAFETY: die_with_parent only calls prctl, which is async-signal-safe.
        unsafe { unshare.pre_exec(die_with_parent) };
        let mut child = match unshare.spawn() {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                say(&format!(
                    "routing {worker} through egress route `{route}` needs util-linux `unshare` on PATH; refusing to start it unrouted"
                ));
                return ExitCode::from(EXIT_SETUP);
            }
            Err(error) => return setup("could not start `unshare`", error),
        };
        let unshare_pid = child.id();
        let inner = || {
            std::fs::read_to_string(dir.join(INNER_PID))
                .ok()
                .and_then(|pid| pid.trim().parse().ok())
                .or(unshare_pid)
        };
        match wait_forwarding(&mut child, inner).await {
            Ok(status) => exit_code(status),
            Err(error) => setup("lost the namespace's launcher", error),
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
    code
}

/// Inside the namespace: brings `lo` up, serves the ports, and runs the command.
pub fn run_inner(args: InnerArgs) -> ExitCode {
    let setup = |what: &str, error: std::io::Error| {
        say(&format!(
            "{what}: {error}; refusing to start the worker unrouted"
        ));
        ExitCode::from(EXIT_SETUP)
    };
    if let Err(error) = loopback_up() {
        return setup("could not bring the namespace's loopback up", error);
    }
    if let Err(error) = std::fs::write(args.sockets.join(INNER_PID), std::process::id().to_string())
    {
        return setup("could not tell the outer launcher this pid", error);
    }
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(error) => return setup("no runtime", error),
    };
    runtime.block_on(async {
        for &port in &args.ports {
            let listener = match TcpListener::bind(("127.0.0.1", port)).await {
                Ok(listener) => listener,
                Err(error) => return setup(&format!("could not bind 127.0.0.1:{port}"), error),
            };
            tokio::spawn(super::bridge::tcp_to_unix(
                listener,
                socket_path(&args.sockets, port),
            ));
            // `localhost` may resolve to ::1 first; serve it there too where IPv6 is on.
            if let Ok(listener) = TcpListener::bind(("::1", port)).await {
                tokio::spawn(super::bridge::tcp_to_unix(
                    listener,
                    socket_path(&args.sockets, port),
                ));
            }
        }
        let mut command = tokio::process::Command::from(command_for(&args.command));
        command.envs(proxy_env(args.socks5, args.http));
        // SAFETY: die_with_parent only calls prctl, which is async-signal-safe.
        unsafe { command.pre_exec(die_with_parent) };
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                say(&format!("could not run `{}`: {error}", args.command[0]));
                return ExitCode::from(if error.kind() == std::io::ErrorKind::NotFound {
                    EXIT_NOT_FOUND
                } else {
                    EXIT_CANNOT_RUN
                });
            }
        };
        let pid = child.id();
        match wait_forwarding(&mut child, || pid).await {
            Ok(status) => exit_code(status),
            Err(error) => setup("lost the worker's process", error),
        }
    })
}

/// Sets `lo` up with `SIOCSIFFLAGS`, as `ip link set lo up` does. The namespace's root (this
/// user, mapped) may: it holds `CAP_NET_ADMIN` over the namespace it made.
fn loopback_up() -> std::io::Result<()> {
    let error = std::io::Error::last_os_error;
    // SAFETY: a socket only for ioctl(2), closed before returning; `ifreq` is plain data,
    // zeroed, with its name and flags set as the kernel reads them.
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if fd < 0 {
            return Err(error());
        }
        let mut request: libc::ifreq = std::mem::zeroed();
        for (slot, byte) in request.ifr_name.iter_mut().zip(b"lo") {
            *slot = *byte as libc::c_char;
        }
        let mut result = libc::ioctl(fd, libc::SIOCGIFFLAGS as _, &mut request);
        if result >= 0 {
            request.ifr_ifru.ifru_flags |= libc::IFF_UP as libc::c_short;
            result = libc::ioctl(fd, libc::SIOCSIFFLAGS as _, &request);
        }
        let failed = (result < 0).then(error);
        libc::close(fd);
        failed.map_or(Ok(()), Err)
    }
}
