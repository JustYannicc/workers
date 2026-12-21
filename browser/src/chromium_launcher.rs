//! The two tiny process modes used to start Chromium inside `netns-run`.
//!
//! The outer mode runs before Tokio starts. The namespace mode observes its own network and waits
//! for the worker's gate before it maps the CDP stdio pipes to Chromium's file descriptors 3/4.

use std::ffi::{OsStr, OsString};
use std::process::ExitCode;

#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;

#[cfg(any(target_os = "linux", test))]
#[derive(Clone)]
pub(crate) struct ProcessWrapper {
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub inherited_fds: Vec<(netns_run::RawFd, netns_run::RawFd)>,
}

#[cfg(target_os = "linux")]
impl ProcessWrapper {
    /// The whole wrapper command line, Chromium's executable and arguments after `--`.
    pub(crate) fn command_line(
        &self,
        chromium: &Path,
        chromium_args: impl IntoIterator<Item = OsString>,
    ) -> Vec<OsString> {
        let mut argv = Vec::with_capacity(self.args.len() + 3);
        argv.push(self.executable.clone().into_os_string());
        argv.extend(self.args.iter().cloned());
        argv.push("--".into());
        argv.push(chromium.as_os_str().to_owned());
        argv.extend(chromium_args);
        argv
    }
}

#[cfg(target_os = "linux")]
use std::path::Path;

const WRAPPER_MODE: &str = "--__iii-netns-chromium";
const EXEC_MODE: &str = "--__iii-chromium-exec";

/// The control socket target inherited by the outer launcher process.
#[cfg(target_os = "linux")]
pub(crate) const CONTROL_FD: std::os::fd::RawFd = 198;

/// Handle internal modes before the worker starts Tokio or registers with iii.
pub fn internal_main() -> Option<ExitCode> {
    // `netns-run` must see its private argument before any thread or runtime starts.
    if let Some(code) = netns_run::inner_main() {
        return Some(code);
    }

    let mut args = std::env::args_os();
    let _program = args.next();
    match args.next().as_deref() {
        Some(mode) if mode == OsStr::new(WRAPPER_MODE) => Some(run_wrapper(args.collect())),
        Some(mode) if mode == OsStr::new(EXEC_MODE) => Some(run_exec(args.collect())),
        _ => None,
    }
}

/// Arguments and inherited descriptor mapping for chromiumoxide's process wrapper.
#[cfg(target_os = "linux")]
pub(crate) fn process_wrapper(
    gate_path: &Path,
    control_fd: std::os::fd::RawFd,
) -> Result<ProcessWrapper, String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("cannot locate the browser launcher executable: {error}"))?;
    Ok(ProcessWrapper {
        executable,
        args: vec![
            WRAPPER_MODE.into(),
            "--gate-path".into(),
            gate_path.as_os_str().to_owned(),
            "--dynamic-fd".into(),
            CONTROL_FD.to_string().into(),
            "--worker-pid".into(),
            std::process::id().to_string().into(),
        ],
        inherited_fds: vec![(control_fd, CONTROL_FD)],
    })
}

fn run_wrapper(args: Vec<OsString>) -> ExitCode {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        eprintln!("browser: confined Chromium launches require Linux");
        ExitCode::from(70)
    }
    #[cfg(target_os = "linux")]
    {
        let WrapperArgs {
            gate_path,
            dynamic_fd,
            worker_pid,
            chromium_args,
        } = match parse_wrapper_args(args) {
            Ok(parsed) => parsed,
            Err(refusal) => {
                eprintln!(
                    "browser: invalid namespace launch request: {}",
                    refusal.reason
                );
                // Once the gate is known the worker is told why, instead of only seeing an exit.
                if let Some(gate_path) = &refusal.gate_path {
                    crate::network_confinement::report_launch_failure(
                        gate_path,
                        &std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            format!("invalid namespace launch request: {}", refusal.reason),
                        ),
                    );
                }
                return ExitCode::from(70);
            }
        };
        // Die with the worker, not only at Chromium's pipe EOF: netns-run's own processes get
        // SIGKILL when this one ends, which takes the whole namespace with them.
        if let Err(error) = watch_worker(worker_pid) {
            eprintln!("browser: {error}");
            crate::network_confinement::report_launch_failure(
                &gate_path,
                &std::io::Error::other(format!("the launcher could not watch the worker: {error}")),
            );
            return ExitCode::from(70);
        }
        let executable = match std::env::current_exe() {
            Ok(executable) => executable,
            Err(error) => {
                eprintln!("browser: cannot locate namespace launcher executable: {error}");
                return ExitCode::from(70);
            }
        };
        let mut argv = Vec::with_capacity(chromium_args.len() + 5);
        argv.push(executable.into_os_string());
        argv.push(EXEC_MODE.into());
        argv.push("--gate-path".into());
        argv.push(gate_path.clone().into_os_string());
        argv.push("--".into());
        argv.extend(chromium_args);

        let spec = netns_run::NetnsSpec {
            nested_userns: true,
            dynamic_forwards: Some(dynamic_fd),
            ..netns_run::NetnsSpec::default()
        };
        match netns_run::run(&spec, &argv, &[]) {
            Ok(status) => netns_run::exit_code(status),
            Err(error) => {
                crate::network_confinement::report_launch_failure(&gate_path, &error);
                let may_have_run = netns_run::may_have_run(&error);
                eprintln!(
                    "browser: network namespace launch failed{}: {error}",
                    if may_have_run {
                        " after Chromium may have started"
                    } else {
                        " before Chromium started"
                    }
                );
                ExitCode::from(70)
            }
        }
    }
}

/// What the outer wrapper was asked to do.
#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq, Eq)]
struct WrapperArgs {
    gate_path: PathBuf,
    dynamic_fd: std::os::fd::RawFd,
    worker_pid: u32,
    chromium_args: Vec<OsString>,
}

/// Why the wrapper's arguments were refused, with the gate when it was already known, so the
/// refusal can be reported there.
#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq, Eq)]
struct ArgsRefusal {
    gate_path: Option<PathBuf>,
    reason: String,
}

#[cfg(target_os = "linux")]
fn parse_wrapper_args(args: Vec<OsString>) -> Result<WrapperArgs, ArgsRefusal> {
    let mut gate_path: Option<PathBuf> = None;
    let parsed = parse_wrapper_args_into(args, &mut gate_path);
    parsed.map_err(|reason| ArgsRefusal {
        gate_path: gate_path.filter(|path| path.is_absolute()),
        reason,
    })
}

#[cfg(target_os = "linux")]
fn parse_wrapper_args_into(
    args: Vec<OsString>,
    gate_path: &mut Option<PathBuf>,
) -> Result<WrapperArgs, String> {
    use std::os::fd::RawFd;

    let mut args = args.into_iter();
    let mut dynamic_fd = None;
    let mut worker_pid = None;
    let mut chromium_args = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--gate-path") => {
                if gate_path.is_some() {
                    return Err("duplicate --gate-path".to_string());
                }
                *gate_path = args.next().map(PathBuf::from);
                if gate_path.is_none() {
                    return Err("missing --gate-path value".to_string());
                }
            }
            Some("--dynamic-fd") => {
                if dynamic_fd.is_some() {
                    return Err("duplicate --dynamic-fd".to_string());
                }
                let value = args
                    .next()
                    .and_then(|value| value.to_str().map(str::to_owned))
                    .ok_or_else(|| "missing --dynamic-fd value".to_string())?;
                let fd = value
                    .parse::<RawFd>()
                    .map_err(|_| "--dynamic-fd must be an open descriptor number".to_string())?;
                if fd <= 2 {
                    return Err("--dynamic-fd must be above standard error".to_string());
                }
                dynamic_fd = Some(fd);
            }
            Some("--worker-pid") => {
                if worker_pid.is_some() {
                    return Err("duplicate --worker-pid".to_string());
                }
                // PID 1 is a real worker: a container entrypoint started without an init.
                let pid = args
                    .next()
                    .and_then(|value| value.to_str().and_then(|v| v.parse::<u32>().ok()))
                    .filter(|pid| *pid >= 1)
                    .ok_or_else(|| "--worker-pid must be a process id".to_string())?;
                worker_pid = Some(pid);
            }
            Some("--") => {
                chromium_args = Some(args.collect::<Vec<_>>());
                break;
            }
            _ => return Err("unknown browser launcher argument".to_string()),
        }
    }
    let gate = gate_path
        .clone()
        .ok_or_else(|| "missing --gate-path".to_string())?;
    let dynamic_fd = dynamic_fd.ok_or_else(|| "missing --dynamic-fd".to_string())?;
    let worker_pid = worker_pid.ok_or_else(|| "missing --worker-pid".to_string())?;
    if !gate.is_absolute() {
        return Err("--gate-path must be absolute".to_string());
    }
    let chromium_args =
        chromium_args.ok_or_else(|| "missing `--` before Chromium arguments".to_string())?;
    if chromium_args.is_empty() {
        return Err("missing Chromium executable".to_string());
    }
    Ok(WrapperArgs {
        gate_path: gate,
        dynamic_fd,
        worker_pid,
        chromium_args,
    })
}

/// Whether a failed `pidfd_open` may fall back to watching for reparenting: kernels before 5.3
/// have no such call (ENOSYS), and older container seccomp profiles refuse it (EPERM).
#[cfg(target_os = "linux")]
fn pidfd_fallback_allowed(errno: Option<i32>) -> bool {
    matches!(errno, Some(libc::ENOSYS | libc::EPERM))
}

/// End this wrapper with SIGKILL as soon as the worker process exits, however it exits.
///
/// `PR_SET_PDEATHSIG` would fire when the worker *thread* that spawned the wrapper exits, which a
/// pooled runtime thread may do while Chromium should keep running, so the wrapper holds a pidfd
/// of the worker process instead. The worker's pid is checked to still be this process's parent
/// after the pidfd is open, so a pid reused after the worker died is never watched.
#[cfg(target_os = "linux")]
fn watch_worker(worker_pid: u32) -> Result<(), String> {
    use std::os::fd::{FromRawFd, OwnedFd};

    let pid = libc::pid_t::try_from(worker_pid).map_err(|_| "worker pid is out of range")?;
    // SAFETY: pidfd_open(2) takes a pid and flags and returns a new descriptor or -1.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    let pidfd = if raw >= 0 {
        // SAFETY: the kernel just returned this descriptor, owned from here on.
        Some(unsafe { OwnedFd::from_raw_fd(raw as std::os::fd::RawFd) })
    } else {
        let error = std::io::Error::last_os_error();
        if !pidfd_fallback_allowed(error.raw_os_error()) {
            return Err(format!("cannot watch the worker process: {error}"));
        }
        None
    };
    // SAFETY: getppid(2) cannot fail.
    if unsafe { libc::getppid() } != pid {
        return Err("the worker that started this launcher has already exited".to_string());
    }
    std::thread::Builder::new()
        .name("worker-watch".to_string())
        .spawn(move || {
            use std::os::fd::AsRawFd;
            match pidfd {
                Some(pidfd) => loop {
                    let mut poll = libc::pollfd {
                        fd: pidfd.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    // SAFETY: one valid pollfd; -1 waits until the worker exits.
                    let ready = unsafe { libc::poll(&mut poll, 1, -1) };
                    if ready > 0 {
                        break;
                    }
                    if ready < 0
                        && std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR)
                    {
                        break;
                    }
                },
                // No pidfd (an old kernel or a seccomp profile that refuses it): watch for this
                // process being reparented.
                // SAFETY: getppid(2) cannot fail.
                None => {
                    while unsafe { libc::getppid() } == pid {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
            }
            // SAFETY: kill(2) of this very process; netns-run's processes follow it.
            unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
        })
        .map_err(|error| format!("cannot start the worker watch: {error}"))?;
    Ok(())
}

fn run_exec(args: Vec<OsString>) -> ExitCode {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        eprintln!("browser: confined Chromium launches require Linux");
        ExitCode::from(70)
    }
    #[cfg(target_os = "linux")]
    {
        let mut args = args.into_iter();
        let mut gate_path = None;
        let mut chromium_args = None;
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--gate-path") if gate_path.is_none() => {
                    gate_path = args.next().map(PathBuf::from);
                }
                Some("--") => {
                    chromium_args = Some(args.collect::<Vec<_>>());
                    break;
                }
                _ => {
                    eprintln!("browser: invalid confined Chromium exec arguments");
                    return ExitCode::from(70);
                }
            }
        }
        let Some(gate_path) = gate_path.filter(|path| path.is_absolute()) else {
            eprintln!("browser: missing absolute namespace gate path");
            return ExitCode::from(70);
        };
        let Some(chromium_args) = chromium_args.filter(|args| !args.is_empty()) else {
            eprintln!("browser: missing Chromium executable");
            return ExitCode::from(70);
        };
        if let Err(error) = crate::network_confinement::report_and_wait(&gate_path) {
            eprintln!("browser: worker refused the network namespace: {error}");
            return ExitCode::from(70);
        }
        exec_chromium(chromium_args)
    }
}

#[cfg(target_os = "linux")]
fn exec_chromium(mut args: Vec<OsString>) -> ExitCode {
    use std::os::unix::process::CommandExt;

    let executable = args.remove(0);
    // Chromium's --remote-debugging-pipe uses fd 3 for commands and fd 4 for responses. The
    // worker's stdin/stdout pipes are its framed transport; redirect ordinary Chromium stdio
    // after duplicating them so log text cannot corrupt CDP frames.
    // SAFETY: only dup2/open/close on this process's inherited stdio descriptors. The inner
    // launcher passed no descriptor above 2 to this process.
    unsafe {
        if libc::dup2(0, 3) < 0 || libc::dup2(1, 4) < 0 {
            let error = std::io::Error::last_os_error();
            eprintln!("browser: cannot prepare Chromium's debugging pipe: {error}");
            return ExitCode::from(70);
        }
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC);
        if null < 0 || libc::dup2(null, 0) < 0 || libc::dup2(null, 1) < 0 {
            let error = std::io::Error::last_os_error();
            if null >= 0 {
                libc::close(null);
            }
            eprintln!("browser: cannot redirect Chromium's standard streams: {error}");
            return ExitCode::from(70);
        }
        libc::close(null);
    }
    let error = std::process::Command::new(&executable).args(&args).exec();
    eprintln!("browser: cannot execute Chromium {:?}: {error}", executable);
    ExitCode::from(if error.kind() == std::io::ErrorKind::NotFound {
        127
    } else {
        126
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_worker_running_as_pid_1_can_start_chromium() {
        let parsed = parse_wrapper_args(args(&[
            "--gate-path",
            "/home/w/.iii-gate.abcdef/s",
            "--dynamic-fd",
            "198",
            "--worker-pid",
            "1",
            "--",
            "/opt/chrome/chrome",
            "--headless",
        ]))
        .expect("pid 1 is a valid worker");
        assert_eq!(parsed.worker_pid, 1);
        assert_eq!(parsed.dynamic_fd, 198);
        assert_eq!(
            parsed.gate_path,
            PathBuf::from("/home/w/.iii-gate.abcdef/s")
        );
        assert_eq!(
            parsed.chromium_args,
            args(&["/opt/chrome/chrome", "--headless"])
        );
    }

    #[test]
    fn a_refused_argument_names_the_gate_once_it_is_known() {
        let refused = parse_wrapper_args(args(&[
            "--gate-path",
            "/home/w/.iii-gate.abcdef/s",
            "--worker-pid",
            "0",
            "--",
            "/opt/chrome/chrome",
        ]))
        .unwrap_err();
        assert_eq!(
            refused,
            ArgsRefusal {
                gate_path: Some(PathBuf::from("/home/w/.iii-gate.abcdef/s")),
                reason: "--worker-pid must be a process id".to_string(),
            }
        );
        let missing = parse_wrapper_args(args(&[
            "--gate-path",
            "/home/w/.iii-gate.abcdef/s",
            "--dynamic-fd",
            "198",
            "--worker-pid",
            "7",
        ]))
        .unwrap_err();
        assert_eq!(
            missing.gate_path,
            Some(PathBuf::from("/home/w/.iii-gate.abcdef/s"))
        );
        assert!(missing.reason.contains("missing `--`"), "{missing:?}");
        // Before the gate is known, or when it is relative, there is nowhere to report.
        let early = parse_wrapper_args(args(&["--worker-pid", "x"])).unwrap_err();
        assert_eq!(early.gate_path, None);
        let relative = parse_wrapper_args(args(&[
            "--gate-path",
            "gate/s",
            "--dynamic-fd",
            "198",
            "--worker-pid",
            "7",
            "--",
            "chrome",
        ]))
        .unwrap_err();
        assert_eq!(relative.gate_path, None);
        assert_eq!(relative.reason, "--gate-path must be absolute");
    }

    #[test]
    fn a_reported_argument_refusal_reaches_the_gate() {
        use std::io::Read;
        let directory = std::env::temp_dir().join(format!(
            "launcher-args-gate-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir(&directory).unwrap();
        let gate = directory.join("s");
        let listener = std::os::unix::net::UnixListener::bind(&gate).unwrap();
        let refused = parse_wrapper_args(args(&[
            "--gate-path",
            gate.to_str().unwrap(),
            "--worker-pid",
            "-3",
        ]))
        .unwrap_err();
        crate::network_confinement::report_launch_failure(
            refused.gate_path.as_deref().unwrap(),
            &std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("invalid namespace launch request: {}", refused.reason),
            ),
        );
        let (mut stream, _) = listener.accept().unwrap();
        let mut length = [0; 4];
        stream.read_exact(&mut length).unwrap();
        let mut bytes = vec![0; u32::from_be_bytes(length) as usize];
        stream.read_exact(&mut bytes).unwrap();
        let (kind, message) = match serde_json::from_slice(&bytes).unwrap() {
            crate::network_confinement::GateMessage::LaunchFailed { kind, message } => {
                (kind, message)
            }
            other => panic!("expected a launch failure, got {other:?}"),
        };
        assert_eq!(kind, "invalid_input");
        assert_eq!(
            crate::network_confinement::classify_launcher_failure(&kind, &message).to_string(),
            "namespace creation refused: invalid namespace launch request (the launch request could not be followed)"
        );
        drop(listener);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn pidfd_open_refusals_from_old_kernels_and_seccomp_fall_back() {
        assert!(pidfd_fallback_allowed(Some(libc::ENOSYS)));
        assert!(pidfd_fallback_allowed(Some(libc::EPERM)));
        assert!(!pidfd_fallback_allowed(Some(libc::ESRCH)));
        assert!(!pidfd_fallback_allowed(Some(libc::EMFILE)));
        assert!(!pidfd_fallback_allowed(None));
    }
}
