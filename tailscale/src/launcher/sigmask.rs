//! The signal mask the launcher was started with, handed on to a worker it runs in place.
//!
//! Rust's `Command` empties the signal mask before it execs, so a worker exec'd by the launcher
//! would lose signals its parent had blocked, which it keeps when Compose starts it directly. The
//! launcher reads its mask once, as it starts (signals 1 to 64, as bits), and sets it again
//! before the exec, after Rust's reset. A routed worker gets the same from `netns-run`.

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
        // No shell: dash empties its own mask as it starts. macOS has no /proc: nothing to read.
        let mut command = std::process::Command::new("grep");
        command.args(["-E", "^SigBlk", "/proc/self/status"]);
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
}
