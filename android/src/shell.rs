//! One open shell per emulator that is driven. Starting `adb` for every move of
//! a finger would be far too slow; in an open shell each line takes as long as
//! `input` does. Lines run in order, each answers when it ran.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use iii_device_control::{Act, Pressed, Step, now_ms, run_steps};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::{Mutex, oneshot};

use crate::adb::{Adb, GONE, serial};
use crate::input;

/// What our own answers begin with; `input` itself is told to be quiet.
const DONE: &str = "iii-done";

pub struct Shell {
    stdin: Mutex<ChildStdin>,
    child: Mutex<Child>,
    pressed: StdMutex<Pressed>,
    pending: StdMutex<HashMap<u64, oneshot::Sender<bool>>>,
    next_id: AtomicU64,
    alive: AtomicBool,
    last_used: AtomicI64,
}

impl Shell {
    pub fn open(adb: &Adb, port: u16) -> Result<Arc<Self>, String> {
        // -T: no terminal, so nothing is echoed.
        let mut child = adb
            .command(&["-s", &serial(port), "shell", "-T"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("adb: {e}"))?;
        let stdin = child.stdin.take().ok_or("adb has no input")?;
        let stdout = child.stdout.take().ok_or("adb has no output")?;
        let shell = Arc::new(Self {
            stdin: Mutex::new(stdin),
            child: Mutex::new(child),
            pressed: StdMutex::default(),
            pending: StdMutex::default(),
            next_id: AtomicU64::new(1),
            alive: AtomicBool::new(true),
            last_used: AtomicI64::new(now_ms()),
        });
        tokio::spawn(shell.clone().read(stdout));
        Ok(shell)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Nobody used it for so long, and nothing is held down in it.
    pub fn is_idle_for(&self, ms: i64) -> bool {
        now_ms() - self.last_used.load(Ordering::Relaxed) > ms && self.pressed().is_empty()
    }

    fn pressed(&self) -> std::sync::MutexGuard<'_, Pressed> {
        self.pressed.lock().unwrap_or_else(|p| p.into_inner())
    }

    async fn read(self: Arc<Self>, stdout: ChildStdout) {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Some((id, worked)) = answer(&line) else {
                continue;
            };
            let waiting = self.waiting().remove(&id);
            if let Some(waiting) = waiting {
                let _ = waiting.send(worked);
            }
        }
        self.alive.store(false, Ordering::SeqCst);
        // Whoever still waits hears that it is gone.
        self.waiting().clear();
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, HashMap<u64, oneshot::Sender<bool>>> {
        self.pending.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Send a command. The answer comes when it ran; `None` when there was
    /// nothing to run.
    async fn write(&self, cmd: &Value) -> Result<Option<oneshot::Receiver<bool>>, String> {
        let line = input::line(cmd)?;
        self.pressed().note(cmd);
        self.last_used.store(now_ms(), Ordering::Relaxed);
        let Some(line) = line else { return Ok(None) };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.waiting().insert(id, tx);
        let line = format!("{line} </dev/null >/dev/null 2>&1; echo {DONE} {id} $?\n");
        let sent = self.stdin.lock().await.write_all(line.as_bytes()).await;
        if sent.is_err() || !self.is_alive() {
            self.waiting().remove(&id);
            return Err(GONE.into());
        }
        Ok(Some(rx))
    }

    /// Send, and wait until Android took it.
    pub async fn call(&self, cmd: Value) -> Result<(), String> {
        let Some(answer) = self.write(&cmd).await? else {
            return Ok(());
        };
        match tokio::time::timeout(Duration::from_secs(10), answer).await {
            Ok(Ok(true)) => Ok(()),
            Ok(Ok(false)) => Err("Android refused the input".into()),
            Ok(Err(_)) => Err(GONE.into()),
            Err(_) => Err("the emulator did not answer in 10s".into()),
        }
    }

    /// Run steps in order, each when the one before it ran. When it can't end,
    /// because somebody takes control or Android refuses a step, it lifts what
    /// it holds down.
    pub async fn play(&self, steps: Vec<Step>, act: &Act) -> Result<(), String> {
        let played = run_steps(steps, || act.check(), |cmd, _| self.call(cmd)).await;
        if played.is_err() {
            self.let_go().await;
        }
        played
    }

    /// Lift every finger that is down, and wait until it is up.
    pub async fn let_go(&self) {
        let up = self.pressed().let_go();
        let lift = async {
            for cmd in up {
                let _ = self.call(cmd).await;
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(2), lift).await;
    }

    pub async fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
        let _ = self.child.lock().await.kill().await;
    }
}

/// `iii-done 7 0`: command 7 ran, and worked.
fn answer(line: &str) -> Option<(u64, bool)> {
    let mut words = line.trim().strip_prefix(DONE)?.split_whitespace();
    let id = words.next()?.parse().ok()?;
    Some((id, words.next()? == "0"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_answers_count() {
        assert_eq!(answer("iii-done 7 0"), Some((7, true)));
        assert_eq!(answer("iii-done 12 255\r"), Some((12, false)));
        for other in ["", "iii-done", "iii-done x 0", "WARNING: linker 7 0"] {
            assert_eq!(answer(other), None, "{other}");
        }
    }
}
