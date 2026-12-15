//! The launchers' children: each SIGTERM, SIGINT, SIGHUP or SIGQUIT passed on once, the end of a
//! child turned into the launcher's own exit, and what a child does between fork and exec.

use std::collections::HashMap;
use std::process::{ExitCode, ExitStatus};
use std::time::{Duration, Instant};

/// How long a signal counts as the same one: Compose may signal the launcher's whole process
/// group and the launcher itself, and both arrive together.
pub const SAME_SIGNAL: Duration = Duration::from_secs(1);

/// Passes each SIGTERM, SIGINT, SIGHUP or SIGQUIT on, but the same signal only once within
/// [`SAME_SIGNAL`] of passing it: the worker, in a group of its own, gets a group signal once,
/// from its launcher, and a later signal (a hang-up, then a termination) still reaches it.
#[derive(Default)]
pub struct Signals {
    passed: HashMap<libc::c_int, Instant>,
}

impl Signals {
    /// Whether `signal`, arriving at `now`, is passed on.
    pub fn take(&mut self, signal: libc::c_int, now: Instant) -> bool {
        if self
            .passed
            .get(&signal)
            .is_some_and(|at| now.saturating_duration_since(*at) < SAME_SIGNAL)
        {
            return false;
        }
        self.passed.insert(signal, now);
        true
    }
}

/// Sends `signal` to `pid`, never to a pid below 2 (0 and 1 name a group or init, and a
/// negative one a group).
pub fn send(pid: i32, signal: libc::c_int) -> bool {
    if pid <= 1 {
        return false;
    }
    // SAFETY: kill(2) on a positive pid; nothing is shared with Rust state.
    unsafe { libc::kill(pid, signal) == 0 }
}

/// Sends `signal` to the process group `group` leads (the worker's own), never to a group below
/// 2.
#[cfg(target_os = "linux")]
pub fn send_group(group: i32, signal: libc::c_int) -> bool {
    if group <= 1 {
        return false;
    }
    // SAFETY: kill(2) on a negated positive pid, which names that process group.
    unsafe { libc::kill(-group, signal) == 0 }
}

/// The launcher exits as its child did: with its code, or 128 plus the signal that ended it.
pub fn exit_code(status: ExitStatus) -> ExitCode {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => ExitCode::from(code as u8),
        (None, Some(signal)) => ExitCode::from(128u8.wrapping_add(signal as u8)),
        (None, None) => ExitCode::FAILURE,
    }
}

/// Between fork and exec: the child gets SIGKILL when the thread that started it ends, so
/// nothing it starts outlives a launcher that was killed; and it checks its parent is still
/// `parent`, since a parent that died before the request took effect sends nothing. With
/// `own_group`, it also starts a process group of its own. Async-signal-safe.
#[cfg(target_os = "linux")]
pub fn child_setup(parent: libc::pid_t, own_group: bool) -> std::io::Result<()> {
    // SAFETY: setpgid(2), prctl(2) and getppid(2) with integer arguments.
    unsafe {
        if own_group && libc::setpgid(0, 0) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if libc::getppid() != parent {
            return Err(std::io::Error::other("the launcher is gone"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn the_launcher_exits_as_its_child_did() {
        // A wait status: the code in the second byte, a signal in the low bits.
        assert_eq!(exit_code(ExitStatus::from_raw(3 << 8)), ExitCode::from(3));
        assert_eq!(exit_code(ExitStatus::from_raw(15)), ExitCode::from(143));
    }

    #[test]
    fn each_signal_passes_once_within_a_second_and_never_to_init_or_a_group() {
        let mut signals = Signals::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(signals.take(libc::SIGTERM, at(0)));
        assert!(!signals.take(libc::SIGTERM, at(300)), "the group's copy");
        assert!(signals.take(libc::SIGHUP, at(400)), "another signal");
        assert!(signals.take(libc::SIGTERM, at(1_200)), "a later one");
        assert!(!signals.take(libc::SIGHUP, at(1_300)));
        assert!(signals.take(libc::SIGHUP, at(1_500)));
        assert!(!send(1, libc::SIGTERM));
        assert!(!send(0, libc::SIGTERM));
        assert!(!send(-5, libc::SIGTERM));
    }
}
