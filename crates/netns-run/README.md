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
        dynamic_forwards: None,
    };
    let argv = ["node".into(), "index.js".into()];
    let env = [("HTTP_PROXY".into(), "http://127.0.0.1:8080".into())];
    match netns_run::run(&spec, &argv, &env) {
        Ok(status) => netns_run::exit_code(status),
        Err(error) if netns_run::may_have_run(&error) => {
            eprintln!("{error}; it may have run, and was stopped");
            std::process::ExitCode::from(70)
        }
        Err(error) => {
            eprintln!("{error}; nothing was run");
            std::process::ExitCode::from(70)
        }
    }
}
```

The whole surface:

```rust
pub struct NetnsSpec { pub forwards: Vec<Forward>, pub masks: Vec<PathBuf>, pub nested_userns: bool, pub dynamic_forwards: Option<RawFd> }
pub struct Forward { pub inner_port: u16, pub target: Target }
pub enum Target { Unix(PathBuf), Fd(RawFd), Tcp(SocketAddr) }

pub fn run(spec: &NetnsSpec, argv: &[OsString], env: &[(OsString, OsString)]) -> io::Result<ExitStatus>;
pub fn inner_main() -> Option<ExitCode>;
pub fn exit_code(status: ExitStatus) -> ExitCode;
pub fn may_have_run(error: &io::Error) -> bool;
pub fn handoff_pair() -> io::Result<(OwnedFd, OwnedFd)>;                          // Unix
pub fn receive_connection(from: BorrowedFd) -> io::Result<Option<(u16, OwnedFd)>>; // Unix
pub fn add_forward(to: BorrowedFd, request_id: u64, inner_port: u16) -> io::Result<()>;    // Unix
pub fn remove_forward(to: BorrowedFd, request_id: u64, inner_port: u16) -> io::Result<()>; // Unix
pub fn receive_handoff(from: BorrowedFd) -> io::Result<Option<Handed>>;                  // Unix
pub enum Handed { Connection { inner_port: u16, socket: OwnedFd },
                  Reply { request_id: u64, inner_port: u16, result: Result<(), ForwardError> } }
pub enum ForwardError { AlreadyExists = 1, InvalidPort = 2, Capacity = 3, SetupFailed = 4 }
pub const PROTOCOL_VERSION: u8;  // 1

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
- **`inner_main`** must be the first thing in `main` of any binary that calls `run`: `run` starts the same binary inside the namespace with [`INNER_ARG`] first. A binary that forgets it gets its own `main` started inside the namespace, as the namespace's root with every capability over it (its network, mounts and processes, not the host's), running whatever that `main` does until it fails or ends; `run` then reports the namespace failing to start, and the child never runs.
- **Targets.** `Unix(path)` and `Tcp(address)` are connected to for each connection accepted inside, and the bytes copied both ways. `Fd(n)` hands each connection over a Unix socket of the calling process instead: one message per connection, the inner port as two bytes big-endian with the connected socket in `SCM_RIGHTS`. When the socket is full, a connection waits up to 10 seconds for the reader to make room (a burst is held, not dropped), and is closed after that. `handoff_pair` makes such a socket pair; `receive_connection` reads one connection. `run` makes the descriptor close-on-exec, and the caller keeps it open until `run` returns. On Linux and the BSDs a descriptor `receive_connection` returns arrives close-on-exec (`MSG_CMSG_CLOEXEC`); macOS has no such flag, so there it is made close-on-exec just after it arrives, and a thread of the caller's that forks and execs in between can pass it on to that program; the same holds for `handoff_pair`'s two ends there.
- **Errors.** None of these ran the child, except where `may_have_run` says so: `PermissionDenied` when this process runs as root (effective uid 0) or holds any effective or permitted capability; `InvalidInput` when the spec or `argv` cannot be followed (no command, a port twice or 0, more than 64 forwards, a mask that does not exist, is `/`, or is not its own real path (relative, or through a symlink), a working folder that is a mask or under one, a `Unix` target that is not a socket now, an `Fd` target that is not an open Unix socket above 2); `Unsupported` off Linux; any other kind when a step of making the namespace failed, with that step and its error in the message (the kernel's own when it refused, such as user namespaces being off), and when a step of starting the child failed after the namespace was ready (its session, its signals, its socket filter, between its fork and its exec): the child never ran, and the message names the step. One error comes after the child may have started: the namespace's first process could not be waited for. It stops the namespace before `run` returns, and `may_have_run` is true for it. `Ok` is the child's status; a child that cannot be executed is reported as a shell does, 127 or 126.

## Dynamic forwards

A run whose spec names `dynamic_forwards: Some(fd)` takes ports added and removed while it runs. Each hands its connections to that one `Fd` target, as a static forward to it does, and they count against `MAX_FORWARDS` together with the static ones. Every static `Fd` forward of such a spec goes to the same descriptor, which must be a `SOCK_SEQPACKET` socket (`handoff_pair` makes one on Linux); otherwise `run` refuses with `InvalidInput`. On the command line it is `--dynamic-forwards fd:N`.

The caller asks over the other end of that pair, and reads the answers among the connections. The child never holds either end, so only the caller can ask.

| Frame | Bytes | Layout |
| --- | --- | --- |
| Connection (to the caller) | 2, one descriptor | `inner_port: u16` BE, the connected socket in `SCM_RIGHTS` |
| Request (from the caller) | 12 | `version: u8 = 1`, `op: u8` (1 AddForward, 2 RemoveForward), `request_id: u64` BE, `inner_port: u16` BE |
| Reply (to the caller) | 13, no descriptor | `version: u8 = 1`, `op: u8 = 0x80`, `request_id: u64` BE, `inner_port: u16` BE, `status: u8` |

Statuses, which do not change: 0 Ok, 1 AlreadyExists, 2 InvalidPort, 3 Capacity, 4 SetupFailed. A request of another version, op or length is dropped without a reply.

- **`add_forward` and `remove_forward` only send.** `receive_handoff` is the one reader: it returns each connection and each reply in the order they came, so a caller waiting for one reply never swallows a connection meant for something else. `receive_connection` still works, and skips replies.
- **Add.** The reply is Ok only once the launcher inside has bound `127.0.0.1:<port>` (and `[::1]` where it can) and registered it, and no connection for the port arrives before that reply. A port forwarded already, statically or dynamically, is AlreadyExists and nothing is replaced. Port 0 is InvalidPort. No room left is Capacity. Any port can be added, those below 1024 included: the namespace lets its own uids listen on any port of its loopback (`net.ipv4.ip_unprivileged_port_start` is 0 inside). A port that cannot be listened on inside (the child holds it, say) is SetupFailed, as is an add whose Ok could not be sent (the port is then closed again) and any request once the namespace is gone.
- **Remove.** The launcher inside stops accepting on the port and closes its listeners first. Every connection it had accepted on that port arrives before the Ok reply, and none after it. A connection still in the kernel's queue, never accepted, is reset as the listener closes. Removing a port that is not forwarded is Ok, again and again. Port 0, and a port the spec forwards statically, are InvalidPort.
- **One at a time.** Requests are done in the order they were sent, each answered before the next starts, and each crosses into the namespace and back: the reply is sent only after the launcher inside has done it.
- **Each answered, or the end.** Every request gets its reply, or the caller's end of the pair reads as closed: the launcher shuts the target socket down when the launcher inside has not answered within 30 seconds (what it did is then unknown, so no reply would be true), when an answer comes for a request that gave up waiting, and when a reply cannot be written to the target. Nothing more crosses after that, connections included; the namespace and its child run on until they end. A caller that reads the end of the pair while `run` still runs has lost its forwards, not its child.
- **The end.** When `run` returns, nothing more is accepted or answered, and the pair closes as it did before, once the caller closes its own copy of the target. A descriptor already handed over belongs to the caller.

## What it guarantees

- **Not for root.** `run` refuses a caller that runs as root (effective uid 0) or holds any effective or permitted capability (`CapEff` or `CapPrm` in `/proc/self/status`, which it must be able to read; a permitted one can be made effective at will), before anything starts. The namespace's root is mapped to the caller's uid, so for root the child would own every root-owned file of the host, and in the nested profile its 65534 would still be the host's root.
- **Made by the launcher itself.** The outer launcher makes the namespaces with `unshare(2)` between fork and exec, in the process it starts: new user, network, mount, IPC, UTS and pid namespaces, the caller's uid and gid mapped to the namespace's root and nothing else (`setgroups` denied). That process forks the namespace's first process, which runs the launcher's inner half, and waits for it, exiting as it did. No program is looked up on `PATH` and none but this binary runs, so a program named `unshare` that the child or another process of the same user plants cannot stand in for it. The inner half is this very binary, executed as `/proc/self/exe`, so a file put at its path since it started is not what runs.
- **Checked by the launcher, not taken on the namespace's word.** Before it relies on anything the namespace says, the outer launcher reads `/proc/<pid>` of the process that reported ready (whose pid the kernel attaches to the message): it must be a child of the process the launcher started, its user, network, mount, pid, IPC and UTS namespaces must each differ from the launcher's own (by device and inode of `/proc/<pid>/ns/*`), and `lo` (known by its name and the kernel's loopback flag, `IFF_LOOPBACK`, together) must be the only interface of its network namespace that is up or holds an address. Every other device must be down and address-less, whatever its kind: such a device carries nothing until it is brought up and given an address, which the child cannot do. That is what lets through the fallback devices a host with tunnel modules loaded gives every new network namespace (`sit0`, `tunl0`, `ip6tnl0`, `gre0`, …), but the check allows any down and address-less device, not only those. To see whether an interface is up, the launcher forks a helper that joins that user namespace (its own, as its owner) and network namespace and asks the kernel over netlink; each answer must carry the sequence number of the request it answers, and one longer than the helper's buffer (`MSG_TRUNC`) is refused. The helper has 5 seconds to answer, after which it is killed; where it cannot answer, only `lo` may be listed in `/proc/<pid>/net/dev` at all. Anything it cannot read refuses. The launcher inside starts the child only once the outer one has checked and said so, so a refusal stops the namespace (by its first process, the one the launcher started; the pid that reported is never signalled) before the child ever starts, and `run` returns the error.
- **Only `lo`.** The child's network namespace holds nothing that is up but its loopback, which the launcher brings up (any other device there, such as a fallback tunnel device, is down with no address, and the child cannot change that). No other loopback port, no host address, no name server (names resolve only through whatever a forward leads to), no internet, and no abstract Unix socket of the host, since those belong to a network namespace.
- **Only Unix, IPv4, IPv6 and netlink sockets.** The child runs behind a seccomp filter, installed after `no_new_privs` and before it execs, in both profiles, that lets `socket(2)` and `socketpair(2)` make only `AF_UNIX`, `AF_INET`, `AF_INET6` and `AF_NETLINK` sockets and refuses every other family with `EAFNOSUPPORT`. Those four are what a program needs for its loopback, Unix sockets and its own routing tables, and all four are held by the namespaces. The rest are refused by default, because some are not network-namespaced: `AF_VSOCK` reaches the hypervisor's host and other guests from any namespace on most kernels, and families such as `AF_ALG`, `AF_BLUETOOTH` or `AF_CAN` reach the kernel or devices of the host. `io_uring` fails with `ENOSYS`, since a ring makes sockets without the `socket(2)` call the filter sees, and a system call of another architecture's table (32-bit x86 or x32 on x86-64) ends the process. The filter is hand-written classic BPF (`src/seccomp.rs`), for x86-64, aarch64 and riscv64; elsewhere `run` refuses. In the nested profile a program's own filter (Chromium's) applies on top of it.
- **The caller's files are the child's.** The child shares the caller's filesystem and, outside the namespace, the caller's uid. It can read and change every file the caller can, the caller's other programs and their state included, unless a mask covers it. Masks are the only filesystem confinement. A Unix socket it can reach by path is a way out through whatever serves it, so mask every folder that holds one it must not reach.

**What holds, and for how long.** While the child runs, the namespace holds: it has no network path but its loopback and its forwards, whatever its code does. What does not hold is the next start. The child runs as the caller's uid on the caller's filesystem, so it can rewrite any file that uid can write and no mask covers: other programs' code, whatever describes how they start, and this launcher's own binary, which the next start of anything runs. Code it leaves there runs unconfined at that next start. Masks narrow what it can reach, and a caller can check what it relies on before it starts (the tailscale worker's `egress-run` checks its assignments file and the routes' state folder), but neither closes it. Only a different uid for the child, or read-only binds over everything it must not change, would; this crate does neither, on purpose: processes of one user are not an adversary boundary, and what runs inside is code its caller chose and read.

**For a browser.** In the nested profile the adversary is a web page. A page can only ask the browser to make requests, and the namespace bounds where those can go: its forwards, and nothing else. A page that has escaped the browser's own sandbox is a process of the caller's uid, and outside this boundary, as it would be without the namespace.
- **Forwards over an inherited descriptor.** Each `127.0.0.1:<inner_port>` (and `[::1]:<inner_port>` where IPv6 is on) is served inside by the launcher. Each connection it accepts crosses to the launcher outside as a descriptor over a socket pair both inherited, which has no path anything could open, and goes to the forward's target from there. A Unix socket target can sit in a masked folder: reachable through its forward, not by path.
- **Masked paths.** `/proc` is the pid namespace's own. Mounts stop propagating, and `/run`, `/var/run`, `/tmp`, `/var/tmp`, `/dev/shm` and `/dev/log` (`BUILT_IN_MASKS`), with every path of `masks`, are covered by empty private folders (a file by `/dev/null`). A path of `masks` must be its own real path: one named through a symlink is refused, not followed (the built-in ones are taken by their real paths, so `/var/run` as a link to `/run` is `/run`). Each mask is mounted on what the launcher inside opened without following a symlink anywhere along its path (`openat2` with `RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS`, or a walk of `O_PATH | O_NOFOLLOW` components on a kernel before 5.6), through `/proc/self/fd`, so a component swapped for a link after the path was checked fails the start instead of moving the mask. The scratch folders come back empty and writable by anyone. `/dev/mqueue` gets a fresh `mqueue` of the namespace's own; System V IPC is its own already. `/dev/pts` gets a fresh `devpts` (`newinstance,ptmxmode=0666`), with `/dev/ptmx` its multiplexer, so the host's terminals are neither listed nor opened by path. `/sys/fs/cgroup` is covered by an empty read-only `tmpfs`: under `systemd --user` the caller's delegated cgroup tree is writable by its uid, and through it the child could kill (`cgroup.kill`), freeze or starve the caller's own unit and its siblings. No cgroup namespace can be made inside, in either profile. So D-Bus, `nscd`, `systemd-resolved`, the host's syslog and another process's sockets under those folders cannot be opened by path. A Unix socket elsewhere still can: mask its folder.
- **No capability.** Before the child starts, the launcher inside drops every capability for good: bounding, effective, permitted, inheritable and ambient sets emptied, securebits locked so running anything as uid 0 grants nothing, `no_new_privs` set, and itself non-dumpable, so the child cannot trace it or open its descriptors. `/proc` shows only the namespace's own processes.
- **No controlling terminal.** The child runs in a session of its own (`setsid`), as the child of the launcher inside. It has no controlling terminal, so even given the caller's terminal as a descriptor it cannot push input into it with `TIOCSTI` for the caller's shell to run outside the namespace (CVE-2017-5226), and cannot open `/dev/tty`.
- **The child is run, signalled and reaped.** The launcher inside is the namespace's first process: it reaps every orphan, passes signals on to the child's process group (which its session leads), and exits as the child did; `run` returns that status.
- **It dies with the launcher.** The process the outer launcher starts gets SIGKILL when the thread that called `run` ends (`PR_SET_PDEATHSIG`), and the namespace's first process gets it when that one ends, which takes every process of the pid namespace with it. A launcher killed outright leaves nothing running.
- **No helper left behind.** After a normal exit, a signal, or a failed setup, no launcher or child process remains; `run` waits for all of them, and for the thread that reads what crosses, before it returns.
- **Nothing privileged.** No setuid helper, no capability, no `unshare`, `ip`, `mount` or bubblewrap binary: unprivileged user namespaces only.
- **Fails closed.** Every step is checked, before anything starts where it can be (the caller, the spec, the masks, the targets, the working folder) and inside otherwise (each mount, the loopback, each listener, the limits, the capability drop, then a read of `/proc/self/status` that it took). If any fails, the launcher inside reports that step to `run` and exits, the child never runs, inside the namespace or out of it, and `run` returns the error. That holds for the child's own steps after the namespace is ready too (its session, its signals, its socket filter, between its fork and its exec, in both profiles): they are reported as the setup failure they are, never as the child's exit status. The outer launcher's own check of the namespace (above) comes before the child starts too.
- **Linux only.** Elsewhere `run` returns `Unsupported` at once and runs nothing.

## Profiles

**Default (`nested_userns: false`).** The namespaces' limits on new namespaces of every kind (`/proc/sys/user/max_*_namespaces`) go to 0, so the child can make none: a nested user namespace would hold capabilities again, over namespaces of its own. The child runs as uid 0 of the namespace, with no capability.

**Nested (`nested_userns: true`)**, for a child that sandboxes itself, such as Chromium. The limits go to 1024 of each kind (`NESTED_LIMIT`) instead of 0. Since Linux 5.12 a process may write a user namespace's id map that includes its parent namespace's uid 0 only if it held `CAP_SETFCAP` in that parent when it made the namespace, so a child that is uid 0 without capabilities could make no usable user namespace. Chromium also refuses to keep its sandbox running as root. So in this profile the launcher forks the child before it gives up its own capabilities, and the child at once moves into a user namespace of its own whose only id is the launcher's uid and gid outside (65534 for a 0), mapped to the namespace's root. It sets `no_new_privs`, waits until the namespace is ready, and execs as that non-root uid. The child's own nested namespaces then map its own uid, which needs no capability: `unshare -Ur`, `unshare --map-current-user` and a browser's sandbox all work. If the launcher fails or dies first, the waiting child runs nothing.

Why that opens no way out:

- **A nested namespace's network is new and empty.** Whatever it makes is a fresh network namespace with only a loopback that is down. It can reach nothing the child could not reach before.
- **Joining the host's network needs what it lacks.** `setns` into another network namespace needs `CAP_SYS_ADMIN` in the user namespace that owns it, which for the host's is the initial one. No process here holds a capability there, and none has a descriptor of the host's network namespace: `/proc` shows only the namespace's own processes, and the child inherits no descriptor but 0, 1 and 2.
- **The child's capabilities reach nothing it was given.** Its own user namespace, and those it makes, own none of the namespaces it runs in: the network, mounts, pid, IPC and UTS namespaces belong to the launcher's user namespace, where the child holds no capability. So it cannot change the loopback, unmount a mask, or signal or trace the launcher.
- **No cgroup namespace.** The limit on cgroup namespaces stays 0 in this profile too: a root of a nested namespace could otherwise mount the cgroup tree it runs in, which the caller's uid owns under a delegated `systemd --user`.
- **Inherited mounts are locked.** A mount namespace made in a less privileged user namespace gets the masks as locked mounts. They cannot be unmounted, or moved or bind-mounted apart from what covers them, to show the host's `/run` or `/tmp` beneath.
- **File capabilities grant nothing new.** A root of a nested namespace can write file capabilities whose owner is the launcher's user outside. A process of that user can do the same on the host with `unshare -Ur` already. Inside the launcher's namespace they grant nothing: every child runs with `no_new_privs`, which stops an exec from granting capabilities, and the launcher has given up its own for good.

## Command line

```text
netns-run [--nested-userns] [--mask PATH]... [--forward 127.0.0.1:PORT=unix:/path|fd:N|tcp:HOST:PORT]... -- ARGV...
```

`tcp:HOST` is an address or a name, resolved once as it starts. `fd:N` is a Unix socket the caller passed in at that number, handed connections as `Target::Fd` describes. It exits as the child did (its code, or 128 plus the signal that ended it), or, having run nothing: 64 for wrong arguments (a port forwarded twice and more than 64 forwards among them), 69 off Linux, 70 when the namespace could not be made or the child could not be started in it, 78 when the spec cannot be followed (a mask or a target that is not there, a working folder under a mask) or it runs as root or with a capability. The one exception is an error after the child may have started (the launcher losing the namespace's first process): 70, and it says the child may have run and was stopped. The crate's own `netns-run` binary is this command line; the tailscale worker serves the same one as `tailscale netns-run`.

## Needs

Linux on x86-64, aarch64 or riscv64, run as an ordinary user without capabilities, with unprivileged user namespaces (`kernel.unprivileged_userns_clone` where the kernel has it, and no seccomp or AppArmor profile that refuses them) and a `/proc` a new namespace may mount a copy of (true on a host; a Docker container needs `--security-opt systempaths=unconfined` and, with Docker's default seccomp profile, `seccomp=unconfined`). No other program.

**Root.** It refuses root rather than run as root. A safe way to support a root caller exists: map the namespace's root to a dedicated unprivileged uid and gid of their own (a range in `/etc/subuid` and `/etc/subgid` for a user that owns nothing), which root may write into the id maps directly, and have the outer launcher drop to that uid too, so that neither half acts as root while it serves the child. The forwards' Unix targets and the working folder would then have to be reachable by that uid. It is not built: nothing runs this as root today.

## Tests

`tests/dynamic.rs` runs dynamic forwards on Linux: a port reachable only after its add is answered, with no connection before the reply; a remove during a burst of 50 connections, whose reply follows every connection it handed over and precedes none; duplicate adds, unknown removes, port 0, a static port, a port the child holds, and capacity; requests interleaved with 200 connections to a static port, none lost; a run that ends with ports still forwarded; the specs it refuses; a dynamic add of port 80; and a request the launcher inside never answers (it is stopped), which closes the pair within the wait instead of leaving the caller waiting. `cargo test` runs the unit tests everywhere, the frames' layout and the socket filter's program among them (run instruction by instruction on each call it must allow, refuse or end). On macOS it also checks that `run` and the command line return `Unsupported` and leave the child's marker file unwritten, and everywhere that a port forwarded twice and too many forwards exit 64. On Linux, `tests/linux.rs` starts the `netns-run` binary for each case: what the child reaches and what it does not (another loopback port, the host's address, DNS, the internet, an abstract socket of the host, a Unix target by path), a forward to a Unix socket, to a TCP address and to an inherited descriptor, a burst of 200 connections through a descriptor forward whose reader starts late, SIGTERM and a killed launcher, leftovers after each, failing closed (a mask that is missing, one that cannot be applied inside, a target that is not there, user namespaces refused), a root or capable caller refused, an `unshare` planted on `PATH` that sends a ready message from the caller's own namespaces never used, the caller's terminal out of the child's reach (`TIOCSTI` and `/dev/tty` on a pseudo-terminal), only the four socket families in both profiles, a fresh `/dev/pts`, the cgroup tree masked (and, where this user's cgroup is delegated to it, a cgroup the test makes under it, with a process in it, out of the child's reach; nothing is remounted, and no cgroup but that one is written), the nested profile against the default, a browser-like child, a setup step after the namespace is ready (the child's socket filter, which cannot go on behind filters that fill the kernel's limit) reported as a setup failure in both profiles, a mask named through a symlink refused, and a host whose new network namespaces hold fallback tunnel devices accepted (the job loads the tunnel modules for it). The namespace check's own unit tests refuse a process sharing the IPC or UTS namespace, and a namespace holding a veth interface that is up or has an address, and accept one that is down and bare; its parser's tests refuse a device named `lo` without the loopback flag, an answer with another request's sequence number, and one cut short by the helper's buffer, and a helper that never answers is killed within its wait. The inner launcher's test checks that a binary replaced since it started still names its process after the binary, not `<name> (deleted)`. When the host refuses unprivileged user namespaces those tests say so and pass, unless `NETNS_RUN_REQUIRE=1` makes them fail instead. In Docker, run them as an ordinary user with `seccomp=unconfined` and `systempaths=unconfined`, and no added capability. The tests make whatever they write to themselves (their own user and mount namespaces, their own pseudo-terminals, a cgroup of their own under a delegated one) and never remount or write a tree they did not make. Each test prints `netns-run-passed: <name>` when it reaches its end, and each that demonstrates a fix prints `netns-run-check: <what>` as it reaches the check that decides it, for the CI job that counts them.
