//! Running git for the worktree functions: no inherited `GIT_*` pointers, no
//! prompt, killed when it takes too long. And one lock per path.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::fs::error::FsError;

pub struct Output {
    /// `None` when the command was stopped: by a signal or by `limit`.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// The trimmed stdout of a successful run that printed something.
    pub fn line(&self) -> Option<&str> {
        let text = self.stdout.trim();
        (self.ok() && !text.is_empty()).then_some(text)
    }
}

/// Reading refs and config takes milliseconds; a slow disk gets a while.
pub const QUICK: Duration = Duration::from_secs(30);

pub async fn git(cwd: &Path, args: &[&str], limit: Duration) -> Result<Output, FsError> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.args(args)
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_TERMINAL_PROMPT", "0")
        // The messages this module reads; hooks keep the person's locale.
        .env("LANGUAGE", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // A group of its own: `git worktree add` writes the files in a child,
    // which would go on writing after git alone was killed.
    #[cfg(unix)]
    cmd.process_group(0);
    let failed = |e: std::io::Error| FsError::new("S216", format!("git failed to start: {e}"));
    let child = cmd.spawn().map_err(failed)?;
    let pid = child.id();
    match tokio::time::timeout(limit, child.wait_with_output()).await {
        Err(_) => {
            kill_group(pid);
            Ok(Output {
                code: None,
                stdout: String::new(),
                stderr: format!("git took longer than {}s", limit.as_secs()),
            })
        }
        Ok(Err(e)) => Err(failed(e)),
        Ok(Ok(out)) => Ok(Output {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }),
    }
}

fn kill_group(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid.and_then(|pid| i32::try_from(pid).ok()) {
        // SAFETY: a plain syscall on the group `git` started above.
        unsafe { libc::killpg(pid, libc::SIGKILL) };
    }
    #[cfg(not(unix))]
    let _ = pid;
}

type PathLock = Arc<tokio::sync::Mutex<()>>;

/// Lets one caller at a time work on `path`; the others wait.
pub async fn hold(path: &Path) -> tokio::sync::OwnedMutexGuard<()> {
    static LOCKS: Mutex<Option<HashMap<PathBuf, PathLock>>> = Mutex::new(None);
    let lock = {
        let mut locks = LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
        let locks = locks.get_or_insert_with(HashMap::new);
        locks.retain(|_, lock| Arc::strong_count(lock) > 1);
        locks.entry(path.to_path_buf()).or_default().clone()
    };
    lock.lock_owned().await
}
