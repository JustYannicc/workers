//! The signals that stop the worker: SIGTERM, SIGINT, and SIGHUP unless the worker was started
//! with SIGHUP ignored (as `nohup` starts it), each of which stops it in order; and a second
//! SIGTERM or SIGINT during that stop, which kills every route daemon and ends it at once.
//! Ctrl-C elsewhere.

use anyhow::Result;

#[cfg(unix)]
use tokio::signal::unix::{Signal, SignalKind, signal};

/// The worker's stop signals, listened for from [`Signals::install`] on.
pub struct Signals {
    #[cfg(unix)]
    term: Signal,
    #[cfg(unix)]
    int: Signal,
    /// `None` when the worker was started with SIGHUP ignored: it stays ignored.
    #[cfg(unix)]
    hup: Option<Signal>,
}

impl Signals {
    /// Starts listening. Until then each of them stops the worker the system's way.
    pub fn install() -> Result<Self> {
        #[cfg(unix)]
        {
            Ok(Self {
                term: signal(SignalKind::terminate())?,
                int: signal(SignalKind::interrupt())?,
                hup: if hangup_ignored() {
                    None
                } else {
                    Some(signal(SignalKind::hangup())?)
                },
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }

    /// Waits for the first stop signal and names it.
    pub async fn first(&mut self) -> &'static str {
        #[cfg(unix)]
        {
            let Self { term, int, hup } = self;
            let hup = async {
                match hup.as_mut() {
                    Some(hup) => hup.recv().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = term.recv() => "SIGTERM",
                _ = int.recv() => "SIGINT",
                _ = hup => "SIGHUP",
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
            "Ctrl-C"
        }
    }

    /// From now on a second SIGTERM or SIGINT ends the worker at once, with the shell's code for
    /// it (143 or 130), without waiting for the orderly stop under way. Every route daemon still
    /// running is SIGKILLed first: on Linux they would die with the worker anyway, elsewhere
    /// they would be left running.
    pub fn exit_on_second(self) {
        #[cfg(unix)]
        {
            let Self {
                mut term, mut int, ..
            } = self;
            tokio::spawn(async move {
                let (signal, code) = tokio::select! {
                    _ = term.recv() => ("SIGTERM", 143),
                    _ = int.recv() => ("SIGINT", 130),
                };
                tracing::warn!(
                    signal,
                    "a second stop signal: killing the route daemons and exiting now"
                );
                tailscale::egress::kill_daemons_and_exit(code);
            });
        }
        #[cfg(not(unix))]
        {
            tokio::spawn(async {
                let _ = tokio::signal::ctrl_c().await;
                tracing::warn!("a second Ctrl-C: killing the route daemons and exiting now");
                tailscale::egress::kill_daemons_and_exit(130);
            });
        }
    }
}

/// Whether SIGHUP is ignored now, as the worker's parent left it.
#[cfg(unix)]
fn hangup_ignored() -> bool {
    // SAFETY: sigaction(2) with no new action only reads the current one into `old`, which is
    // zeroed plain data of the right type.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        libc::sigaction(libc::SIGHUP, std::ptr::null(), &mut old) == 0
            && old.sa_sigaction == libc::SIG_IGN
    }
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn an_ignored_hangup_is_seen_as_ignored() {
        // Only this test touches SIGHUP in this process.
        // SAFETY: signal(2) with SIG_IGN and then the previous disposition back.
        unsafe {
            let before = libc::signal(libc::SIGHUP, libc::SIG_IGN);
            assert!(super::hangup_ignored());
            libc::signal(libc::SIGHUP, libc::SIG_DFL);
            assert!(!super::hangup_ignored());
            libc::signal(libc::SIGHUP, before);
        }
    }
}
