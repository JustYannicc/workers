//! The signal mask the launcher was started with, and the signals it was started ignoring,
//! handed on to the worker.
//!
//! Rust's `Command` empties the signal mask in the child before it execs, so a worker started
//! through the launcher would lose signals its parent had blocked, which it keeps when Compose
//! starts it directly. The launcher reads its mask once, as it starts (signals 1 to 64, as bits),
//! carries it into the namespace as `--sigmask`, and sets it again between fork and exec, after
//! Rust's reset.

//! A routed worker is started by a launcher that handles SIGTERM, SIGINT, SIGHUP and SIGQUIT to
//! pass them on, and a handled signal is reset to its default by an exec. So the launcher reads
//! which of the four it was started ignoring ([`ignored`]), before it handles any, and ignores
//! them again in the worker between fork and exec ([`ignore`]), as an exec would have kept them.

/// The signals a launcher handles, whose ignored disposition it hands on.
pub const HANDLED: [libc::c_int; 4] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT];

/// Which of [`HANDLED`] this process ignores now, as bits (bit `n - 1` for signal `n`).
pub fn ignored() -> u64 {
    HANDLED.iter().fold(0u64, |bits, &signal| {
        // SAFETY: sigaction(2) with no new action only reads the current one into `old`.
        let ignoring = unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &raw mut old) == 0
                && old.sa_sigaction == libc::SIG_IGN
        };
        if ignoring {
            bits | 1 << (signal - 1)
        } else {
            bits
        }
    })
}

/// Ignores each of [`HANDLED`] that `bits` names. Async-signal-safe, for between fork and exec.
/// Only the routed path, on Linux, starts a worker that needs it.
#[cfg(any(target_os = "linux", test))]
pub fn ignore(bits: u64) -> std::io::Result<()> {
    for signal in HANDLED {
        // SAFETY: signal(2) setting SIG_IGN, which is async-signal-safe.
        if bits & 1 << (signal - 1) != 0
            && unsafe { libc::signal(signal, libc::SIG_IGN) } == libc::SIG_ERR
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The calling thread's signal mask, signals 1 to 64 as bits (bit `n - 1` for signal `n`).
pub fn current() -> u64 {
    // SAFETY: pthread_sigmask(2) only reads the mask into a zeroed set; sigismember(3) reads it.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        if libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &raw mut set) != 0 {
            return 0;
        }
        (1..=64).fold(0u64, |bits, signal| {
            if libc::sigismember(&raw const set, signal) == 1 {
                bits | 1 << (signal - 1)
            } else {
                bits
            }
        })
    }
}

/// Sets the calling thread's signal mask to `bits`. Async-signal-safe, for between fork and
/// exec; a signal the platform does not have is left out.
pub fn restore(bits: u64) -> std::io::Result<()> {
    // SAFETY: sigemptyset(3), sigaddset(3) and pthread_sigmask(2) on a set on this stack.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&raw mut set);
        for signal in 1..=64 {
            if bits & 1 << (signal - 1) != 0 {
                libc::sigaddset(&raw mut set, signal);
            }
        }
        match libc::pthread_sigmask(libc::SIG_SETMASK, &raw const set, std::ptr::null_mut()) {
            0 => Ok(()),
            error => Err(std::io::Error::from_raw_os_error(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocked_signal_survives_rusts_reset_through_the_exec() {
        use std::os::unix::process::CommandExt;
        let bits = 1u64 << (libc::SIGUSR1 - 1);
        let mut command = std::process::Command::new("sh");
        command.args([
            "-c",
            // `exec`: some shells, dash among them, unblock every signal in what they start.
            "exec grep -E '^SigBlk' /proc/self/status 2>/dev/null",
        ]);
        // SAFETY: restore is async-signal-safe.
        unsafe {
            command.pre_exec(move || restore(bits));
        }
        let shown = String::from_utf8(command.output().unwrap().stdout).unwrap();
        if let Some(blocked) = shown.trim().strip_prefix("SigBlk:") {
            let mask = u64::from_str_radix(blocked.trim(), 16).unwrap();
            assert_eq!(mask & bits, bits, "{shown}");
        }
        // This thread's own mask is untouched.
        assert_eq!(current() & bits, 0);
    }

    #[test]
    fn an_ignored_signal_is_ignored_again_in_the_child() {
        use std::os::unix::process::CommandExt;
        let hangup = 1u64 << (libc::SIGHUP - 1);
        let mut command = std::process::Command::new("sh");
        command.args([
            "-c",
            "grep -E '^SigIgn' /proc/self/status 2>/dev/null || echo none",
        ]);
        // SAFETY: ignore is async-signal-safe.
        unsafe {
            command.pre_exec(move || ignore(hangup));
        }
        let shown = String::from_utf8(command.output().unwrap().stdout).unwrap();
        if let Some(ignoring) = shown.trim().strip_prefix("SigIgn:") {
            let mask = u64::from_str_radix(ignoring.trim(), 16).unwrap();
            assert_eq!(mask & hangup, hangup, "{shown}");
        }
    }
}
