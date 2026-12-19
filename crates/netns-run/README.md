# netns-run

Runs a command in new, unprivileged user, network, mount, pid, IPC and UTS namespaces whose only network is their own loopback, with chosen `127.0.0.1` ports forwarded out of it. A library, linked by path (`netns-run = { path = "../crates/netns-run" }`), with a small command line over it. The tailscale worker's `egress-run` launcher is built on it.

## Use

```rust
use netns_run::{Forward, NetnsSpec, Target};

fn main() -> std::process::ExitCode {
    // First, before any thread starts: inside the namespace, the launcher is this same binary.
    if let Some(code) = netns_run::inner_main() {
        return code;
    }
    let spec = NetnsSpec {
        forwards: vec![
            Forward { inner_port: 49134, target: Target::Tcp("127.0.0.1:49134".parse().unwrap()) },
            Forward { inner_port: 8080, target: Target::Unix("/srv/proxy/socket".into()) },
        ],
        masks: vec!["/srv/proxy".into()],
        nested_userns: false,
    };
    let argv = ["node".into(), "index.js".into()];
    let env = [("HTTP_PROXY".into(), "http://127.0.0.1:8080".into())];
    match netns_run::run(&spec, &argv, &env) {
        Ok(status) => netns_run::exit_code(status),
        Err(error) => {
            eprintln!("{error}; nothing was run");
            std::process::ExitCode::from(70)
        }
    }
}
```

The whole surface:

```rust
pub struct NetnsSpec { pub forwards: Vec<Forward>, pub masks: Vec<PathBuf>, pub nested_userns: bool }
pub struct Forward { pub inner_port: u16, pub target: Target }
pub enum Target { Unix(PathBuf), Fd(RawFd), Tcp(SocketAddr) }

pub fn run(spec: &NetnsSpec, argv: &[OsString], env: &[(OsString, OsString)]) -> io::Result<ExitStatus>;
pub fn inner_main() -> Option<ExitCode>;
pub fn exit_code(status: ExitStatus) -> ExitCode;
pub fn handoff_pair() -> io::Result<(OwnedFd, OwnedFd)>;                          // Unix
pub fn receive_connection(from: BorrowedFd) -> io::Result<Option<(u16, OwnedFd)>>; // Unix

impl FromStr for Forward  // "127.0.0.1:PORT=unix:/path" | "…=fd:N" | "…=tcp:HOST:PORT"
impl FromStr for Target

pub const BUILT_IN_MASKS: [&str; 6];
pub const MAX_FORWARDS: usize;   // 64
pub const NESTED_LIMIT: u32;     // 1024
pub const INNER_ARG: &str;
pub const EXIT_SETUP: u8;        // 70
pub mod cli { pub fn main(program: &str, args) -> ExitCode; pub fn parse(args) -> Result<(NetnsSpec, Vec<OsString>), String>; … }
```

- **`run`** starts `argv` in the namespace and blocks until it ends. `argv[0]` is found on `PATH`; `env` is set on top of this process's environment. The child gets descriptors 0, 1 and 2 as this process has them and no other, the calling thread's signal mask, and SIGTERM, SIGINT, SIGHUP and SIGQUIT ignored where this process ignores them. While it runs, those four signals are passed on to the child's process group, each once within a second (a supervisor that signals the launcher's group and the launcher arrives once), and the handlers stay installed after it returns, so run it in a process whose job is the child. It starts a Tokio runtime of its own, so it must not be called from inside one, and the calling thread must live until it returns.
- **`inner_main`** must be the first thing in `main` of any binary that calls `run`: `run` starts the same binary inside the namespace with [`INNER_ARG`] first. A binary that forgets it gets its own `main` started inside, which `run` reports as the namespace failing to start; the child never runs.
- **Targets.** `Unix(path)` and `Tcp(address)` are connected to for each connection accepted inside, and the bytes copied both ways. `Fd(n)` hands each connection over a Unix socket of the calling process instead: one message per connection, the inner port as two bytes big-endian with the connected socket in `SCM_RIGHTS`, sent without waiting (a connection the socket has no room for is closed). `handoff_pair` makes such a socket pair; `receive_connection` reads one connection. `run` makes the descriptor close-on-exec, and the caller keeps it open until `run` returns.
- **Errors**, none of which ran the child: `InvalidInput` when the spec or `argv` cannot be followed (no command, a port twice or 0, more than 64 forwards, a mask that does not exist or is `/`, a working folder that is a mask or under one, a `Unix` target that is not a socket now, an `Fd` target that is not an open Unix socket above 2); `NotFound` when util-linux `unshare` is not on `PATH`; `Unsupported` off Linux; any other kind when a step of making the namespace failed, with that step and its error in the message (`unshare`'s own words when it refused, such as user namespaces being off). `Ok` is the child's status; a child that cannot be executed is reported as a shell does, 127 or 126.

## What it guarantees

- **Only `lo`.** The child runs in new user, network, mount, pid, IPC and UTS namespaces, made with `unshare --user --map-root-user --net --mount --ipc --uts --pid --fork --mount-proc --kill-child`. Its network namespace holds nothing but its loopback, which the launcher brings up. No other loopback port, no host address, no name server (names resolve only through whatever a forward leads to), no internet, and no abstract Unix socket of the host, since those belong to a network namespace.
- **Forwards over an inherited descriptor.** Each `127.0.0.1:<inner_port>` (and `[::1]:<inner_port>` where IPv6 is on) is served inside by the launcher. Each connection it accepts crosses to the launcher outside as a descriptor over a socket pair both inherited, which has no path anything could open, and goes to the forward's target from there. A Unix socket target can sit in a masked folder: reachable through its forward, not by path.
- **Masked paths.** Mounts stop propagating, and `/run`, `/var/run`, `/tmp`, `/var/tmp`, `/dev/shm` and `/dev/log` (`BUILT_IN_MASKS`), with every path of `masks`, are covered by empty private folders (a file by `/dev/null`). The scratch folders come back empty and writable by anyone. `/dev/mqueue` gets a fresh `mqueue` of the namespace's own; System V IPC is its own already. So D-Bus, `nscd`, `systemd-resolved`, the host's syslog and another process's sockets under those folders cannot be opened by path. A Unix socket elsewhere still can: mask its folder.
- **No capability.** Before the child starts, the launcher inside drops every capability for good: bounding, effective, permitted, inheritable and ambient sets emptied, securebits locked so running anything as uid 0 grants nothing, `no_new_privs` set, and itself non-dumpable, so the child cannot trace it or open its descriptors. `/proc` shows only the namespace's own processes.
- **The child is run, signalled and reaped.** It runs in a process group of its own, as the child of the launcher inside, which is the namespace's first process, reaps every orphan, passes signals on to the child's group, and exits as the child did; `run` returns that status.
- **It dies with the launcher.** `unshare` gets SIGKILL when the thread that called `run` ends (`PR_SET_PDEATHSIG`), and kills the launcher inside (`--kill-child`), whose end takes every process of the pid namespace with it. A launcher killed outright leaves nothing running.
- **No helper left behind.** After a normal exit, a signal, or a failed setup, no `unshare`, launcher or child process remains; `run` waits for all of them, and for the thread that reads what crosses, before it returns.
- **Nothing privileged.** No setuid helper, no capability, no `ip`, `mount` or bubblewrap binary: util-linux `unshare` and unprivileged user namespaces only.
- **Fails closed.** Every step is checked, before anything starts where it can be (the spec, the masks, the targets, the working folder) and inside otherwise (each mount, the loopback, each listener, the limits, the capability drop, then a read of `/proc/self/status` that it took). If any fails, the launcher inside reports that step to `run` and exits, the child never runs, inside the namespace or out of it, and `run` returns the error.
- **Linux only.** Elsewhere `run` returns `Unsupported` at once and runs nothing.

## Profiles

**Default (`nested_userns: false`).** The namespaces' limits on new namespaces of every kind (`/proc/sys/user/max_*_namespaces`) go to 0, so the child can make none: a nested user namespace would hold capabilities again, over namespaces of its own. The child runs as uid 0 of the namespace, with no capability.

**Nested (`nested_userns: true`)**, for a child that sandboxes itself, such as Chromium. The limits go to 1024 of each kind (`NESTED_LIMIT`) instead of 0. Since Linux 5.12 a process may write a user namespace's id map that includes its parent namespace's uid 0 only if it held `CAP_SETFCAP` in that parent when it made the namespace, so a child that is uid 0 without capabilities could make no usable user namespace. Chromium also refuses to keep its sandbox running as root. So in this profile the launcher forks the child before it gives up its own capabilities, and the child at once moves into a user namespace of its own whose only id is the launcher's uid and gid outside (65534 for a 0), mapped to the namespace's root. It sets `no_new_privs`, waits until the namespace is ready, and execs as that non-root uid. The child's own nested namespaces then map its own uid, which needs no capability: `unshare -Ur`, `unshare --map-current-user` and a browser's sandbox all work. If the launcher fails or dies first, the waiting child runs nothing.

Why that opens no way out:

- **A nested namespace's network is new and empty.** Whatever it makes is a fresh network namespace with only a loopback that is down. It can reach nothing the child could not reach before.
- **Joining the host's network needs what it lacks.** `setns` into another network namespace needs `CAP_SYS_ADMIN` in the user namespace that owns it, which for the host's is the initial one. No process here holds a capability there, and none has a descriptor of the host's network namespace: `/proc` shows only the namespace's own processes, and the child inherits no descriptor but 0, 1 and 2.
- **The child's capabilities reach nothing it was given.** Its own user namespace, and those it makes, own none of the namespaces it runs in: the network, mounts, pid, IPC and UTS namespaces belong to the launcher's user namespace, where the child holds no capability. So it cannot change the loopback, unmount a mask, or signal or trace the launcher.
- **Inherited mounts are locked.** A mount namespace made in a less privileged user namespace gets the masks as locked mounts. They cannot be unmounted, or moved or bind-mounted apart from what covers them, to show the host's `/run` or `/tmp` beneath.
- **File capabilities grant nothing new.** A root of a nested namespace can write file capabilities whose owner is the launcher's user outside. A process of that user can do the same on the host with `unshare -Ur` already. Inside the launcher's namespace they grant nothing: every child runs with `no_new_privs`, which stops an exec from granting capabilities, and the launcher has given up its own for good.

## Command line

```text
netns-run [--nested-userns] [--mask PATH]... [--forward 127.0.0.1:PORT=unix:/path|fd:N|tcp:HOST:PORT]... -- ARGV...
```

`tcp:HOST` is an address or a name, resolved once as it starts. `fd:N` is a Unix socket the caller passed in at that number, handed connections as `Target::Fd` describes. It exits as the child did (its code, or 128 plus the signal that ended it), or, having run nothing: 64 for wrong arguments, 69 off Linux, 70 when the namespace could not be made or `unshare` is missing, 78 when the spec cannot be followed (a mask or a target that is not there, a working folder under a mask). The crate's own `netns-run` binary is this command line; the tailscale worker serves the same one as `tailscale netns-run`.

## Needs

Linux with unprivileged user namespaces (`kernel.unprivileged_userns_clone` where the kernel has it, and no seccomp or AppArmor profile that refuses them), a `/proc` a new namespace may mount a copy of (true on a host; a Docker container needs `--security-opt systempaths=unconfined` and, with Docker's default seccomp profile, `seccomp=unconfined`), and util-linux `unshare` on `PATH`.

## Tests

`cargo test` runs the unit tests everywhere. On macOS it also checks that `run` and the command line return `Unsupported` and leave the child's marker file unwritten. On Linux, `tests/linux.rs` starts the `netns-run` binary for each case: what the child reaches and what it does not (another loopback port, the host's address, DNS, the internet, an abstract socket of the host, a Unix target by path), a forward to a Unix socket, to a TCP address and to an inherited descriptor, SIGTERM and a killed launcher, leftovers after each, failing closed (a mask that is missing, one that cannot be applied inside, a target that is not there, `unshare` refusing), the nested profile against the default, and a browser-like child. When the host refuses unprivileged user namespaces those tests say so and pass, unless `NETNS_RUN_REQUIRE=1` makes them fail instead. In Docker, run them as an ordinary user with `seccomp=unconfined` and `systempaths=unconfined`.
