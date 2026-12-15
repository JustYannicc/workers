//! The launcher's child: signals passed on to it, and its end turned into the launcher's own.

use std::process::{ExitCode, ExitStatus};

use tokio::process::Child;
use tokio::signal::unix::{SignalKind, signal};

/// Waits for `child`, passing SIGTERM and SIGINT on to the process `target` names (the child
/// itself, unless it says otherwise) as they arrive.
pub async fn wait_forwarding(
    child: &mut Child,
    target: impl Fn() -> Option<u32>,
) -> std::io::Result<ExitStatus> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    loop {
        tokio::select! {
            status = child.wait() => return status,
            _ = terminate.recv() => send(target(), libc::SIGTERM),
            _ = interrupt.recv() => send(target(), libc::SIGINT),
        }
    }
}

fn send(pid: Option<u32>, signal: libc::c_int) {
    if let Some(pid) = pid.and_then(|pid| libc::pid_t::try_from(pid).ok()) {
        // SAFETY: kill(2) on a pid of our own child; nothing is shared with Rust state.
        unsafe { libc::kill(pid, signal) };
    }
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

/// Makes the child get SIGKILL when the thread that started it ends, so nothing it started
/// outlives a launcher that was killed. Called between fork and exec.
#[cfg(target_os = "linux")]
pub fn die_with_parent() -> std::io::Result<()> {
    // SAFETY: prctl(2) with integer arguments, async-signal-safe.
    let set = unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) };
    if set != 0 {
        return Err(std::io::Error::last_os_error());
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

    #[tokio::test]
    async fn the_child_is_waited_for() {
        let mut child = tokio::process::Command::new("/bin/sh")
            .args(["-c", "exit 7"])
            .spawn()
            .unwrap();
        let status = wait_forwarding(&mut child, || None).await.unwrap();
        assert_eq!(status.code(), Some(7));
    }
}
