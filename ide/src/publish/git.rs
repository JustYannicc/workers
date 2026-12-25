//! Running git for a checkout.
//!
//! Every command is an argument list, never a line for a shell, and runs like
//! a `shell::exec`: with the configured environment, in a session of its own
//! without a terminal, and confined when the call is. File names go through
//! stdin and each says that it is a name, so one that starts with `-`, holds a
//! newline or looks like a pattern is only that.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

use super::address::clean;
use crate::config::ShellConfig;
use crate::exec::host::{build_command, kill_process_group};
use crate::exec::policy::ExecOverrides;

const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Hooks run formatters and whole test suites. A test doesn't wait that long.
pub(super) const HOOKS_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 15 } else { 600 });
/// How long git may take to put its locks away once it is told to end.
const END_TIMEOUT: Duration = Duration::from_secs(3);
/// How long output is still read once git ended: a hook can leave a process
/// behind that keeps the pipe open.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// Enough of a diff to describe it.
const START_OF_OUTPUT: usize = 512 * 1024;
/// As in the page (`git-actions.ts`): other editors and agents run git here
/// too, and their locks last milliseconds.
pub(super) const LOCK_RETRY_MS: [u64; 4] = [150, 300, 600, 1_500];

/// What would lead git to another repository than the folder's.
const NOT_INHERITED: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "SSH_ASKPASS",
];

/// Nobody is there to answer: a missing sign-in has to be an error, neither a
/// question nor a window. An empty `GIT_ASKPASS` also turns off the one of the
/// configuration. git's own words stay English, since some are read here.
const QUIET: [(&str, &str); 6] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_ASKPASS", ""),
    ("SSH_ASKPASS_REQUIRE", "never"),
    ("GCM_INTERACTIVE", "never"),
    ("GIT_EDITOR", ":"),
    ("LANGUAGE", "en"),
];

#[derive(Clone)]
pub(super) struct Git {
    cfg: Arc<ShellConfig>,
    /// `cwd` is the checkout's top.
    overrides: ExecOverrides,
}

/// One command, before it runs.
pub(super) struct Command {
    args: Vec<String>,
    /// A person's words, which the configured deny list is not about.
    message: Option<String>,
    stdin: Option<Vec<u8>>,
    env: Vec<(&'static str, String)>,
    /// One more setting for git, beside those its environment may have.
    setting: Option<(String, String)>,
    timeout: Duration,
    only_start: bool,
}

pub(super) struct Output {
    ended_well: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
    timed_out: bool,
}

pub(super) fn git(args: &[&str]) -> Command {
    Command {
        args: args.iter().map(|arg| arg.to_string()).collect(),
        message: None,
        stdin: None,
        env: Vec::new(),
        setting: None,
        timeout: READ_TIMEOUT,
        only_start: false,
    }
}

/// A read of the working tree that writes nothing, not even a refreshed index,
/// which would tell every observer of the repository that it changed.
pub(super) fn look(args: &[&str]) -> Command {
    let mut command = git(&["--no-optional-locks", "-c", "core.fsmonitor=false"]);
    command.args.extend(args.iter().map(|arg| arg.to_string()));
    command
}

/// Each name behind `before`, and a NUL after it.
fn ended<'a>(names: impl IntoIterator<Item = &'a [u8]>, before: &[u8]) -> Vec<u8> {
    names
        .into_iter()
        .flat_map(|name| [before, name, b"\0".as_slice()].concat())
        .collect()
}

/// A `git log`. Checking signatures runs a program that the repository's
/// configuration names, and puts what it says before the commit.
pub(super) fn log(args: &[&str]) -> Command {
    let mut command = git(&["log", "--no-show-signature"]);
    command.args.extend(args.iter().map(|arg| arg.to_string()));
    command
}

impl Command {
    /// Names on stdin as they are, for `git update-index -z --stdin`.
    pub fn names<'a>(mut self, names: impl IntoIterator<Item = &'a [u8]>) -> Self {
        self.stdin = Some(ended(names, b""));
        self
    }

    /// Its pathspecs: exactly these files, named from the checkout's top.
    pub fn files<'a>(mut self, files: impl IntoIterator<Item = &'a [u8]>) -> Self {
        self.args
            .extend(["--pathspec-from-file=-", "--pathspec-file-nul"].map(String::from));
        // Not `--literal-pathspecs`: hooks would inherit it.
        self.stdin = Some(ended(files, b":(top,literal)"));
        self
    }

    pub fn message(mut self, message: &str) -> Self {
        self.message = Some(message.to_string());
        self
    }

    /// The start of its output is enough.
    pub fn only_start(mut self) -> Self {
        self.only_start = true;
        self
    }

    pub fn env(mut self, key: &'static str, value: impl AsRef<Path>) -> Self {
        self.env
            .push((key, value.as_ref().to_string_lossy().into_owned()));
        self
    }

    pub fn setting(mut self, key: String, value: &str) -> Self {
        self.setting = Some((key, value.to_string()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

impl Output {
    pub fn ok(&self) -> bool {
        self.ended_well
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// One value: the output without the newline git ends it with.
    pub fn line(&self) -> String {
        let text = self.text();
        text.strip_suffix('\n').unwrap_or(&text).to_string()
    }

    /// Everything git and its hooks said. Not cleaned yet.
    pub fn said(&self) -> String {
        let (out, err) = (self.text(), &self.stderr);
        match (out.trim().is_empty(), err.trim().is_empty()) {
            (true, _) => err.clone(),
            (false, true) => out,
            (false, false) => format!("{err}\n{out}"),
        }
    }

    /// Why it failed, in git's words. Not cleaned yet.
    pub fn why(&self) -> String {
        if self.timed_out {
            return "it took too long and was ended".to_string();
        }
        let said = self.said();
        match said.trim() {
            "" => "git gave no reason".to_string(),
            said => said.to_string(),
        }
    }

    pub fn is_locked(&self) -> bool {
        !self.ended_well
            && [
                "index.lock",
                "could not write index",
                "could not lock config file",
            ]
            .iter()
            .any(|lock| self.stderr.contains(lock))
    }
}

impl Git {
    pub fn new(cfg: Arc<ShellConfig>, overrides: ExecOverrides) -> Self {
        Self { cfg, overrides }
    }

    /// Runs a command, whatever it ends with. `Err` only when it couldn't run.
    pub async fn run(&self, command: Command) -> Result<Output, String> {
        // Without a name, some commands take all files there are.
        if command.stdin.as_ref().is_some_and(Vec::is_empty) {
            return Err("no file was named".to_string());
        }
        let mut argv = vec!["git".to_string()];
        argv.extend(command.args);
        self.cfg.is_command_allowed(&argv)?;
        if let Some(message) = command.message {
            argv.extend(["-m".to_string(), message]);
        }
        let mut cmd = build_command(&argv, &self.cfg, &self.overrides)?;
        for key in NOT_INHERITED {
            cmd.env_remove(key);
        }
        cmd.envs(QUIET);
        // A test means the same on every machine.
        #[cfg(test)]
        cmd.envs([
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ]);
        cmd.envs(command.env);
        if let Some((key, value)) = command.setting {
            let count = self.settings_in(&cmd);
            cmd.env("GIT_CONFIG_COUNT", (count + 1).to_string())
                .env(format!("GIT_CONFIG_KEY_{count}"), key)
                .env(format!("GIT_CONFIG_VALUE_{count}"), value);
        }
        cmd.stdin(if command.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        // A worker that ends lets a commit or a push finish rather than break
        // off in the middle.
        cmd.kill_on_drop(false);
        let mut child = cmd
            .spawn()
            .map_err(|error| format!("git can't be started: {error}"))?;
        if let (Some(input), Some(mut stdin)) = (command.stdin, child.stdin.take()) {
            tokio::spawn(async move {
                let _ = stdin.write_all(&input).await;
                let _ = stdin.shutdown().await;
            });
        }
        let stdout = Drain::start(child.stdout.take());
        let stderr = Drain::start(child.stderr.take());
        let (status, timed_out) = match tokio::time::timeout(command.timeout, child.wait()).await {
            Ok(status) => (status, false),
            Err(_) => {
                ask_to_end(child.id());
                let ended = tokio::time::timeout(END_TIMEOUT, child.wait()).await;
                let status = match ended {
                    Ok(status) => status,
                    Err(_) => {
                        kill_process_group(child.id());
                        let _ = child.start_kill();
                        child.wait().await
                    }
                };
                (status, true)
            }
        };
        let status = status.map_err(|error| format!("git can't be waited for: {error}"))?;
        let (mut stdout, stderr) = (stdout.end().await, stderr.end().await);
        if command.only_start {
            stdout.truncate(START_OF_OUTPUT);
        } else if stdout.len() > MAX_OUTPUT {
            return Err("git's answer is too long to be read".to_string());
        }
        Ok(Output {
            ended_well: status.success() && !timed_out,
            stdout,
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            timed_out,
        })
    }

    /// How many settings git already gets through the environment, such as the
    /// sign-in of a container.
    fn settings_in(&self, cmd: &tokio::process::Command) -> usize {
        const COUNT: &str = "GIT_CONFIG_COUNT";
        let given = cmd.as_std().get_envs().find(|(key, _)| *key == COUNT);
        let count = match given {
            Some((_, value)) => value.map(OsStr::to_os_string),
            None if self.cfg.env.inherit => std::env::var_os(COUNT),
            None => None,
        };
        count
            .and_then(|count| count.to_str()?.parse().ok())
            .unwrap_or(0)
    }

    /// Runs a command that has to end well.
    pub async fn read(&self, command: Command) -> Result<Output, String> {
        let output = self.run(command).await?;
        if output.ok() {
            Ok(output)
        } else {
            Err(clean(&output.why()))
        }
    }

    /// One value, `None` when git ends without it.
    pub async fn value(&self, args: &[&str]) -> Result<Option<String>, String> {
        let output = self.run(git(args)).await?;
        Ok(output.ok().then(|| output.line()))
    }

    /// Runs a command that writes, again when another git holds the lock: git
    /// takes it before it changes anything.
    pub async fn write(&self, command: impl Fn() -> Command) -> Result<Output, String> {
        for wait in LOCK_RETRY_MS {
            let output = self.run(command()).await?;
            if !output.is_locked() {
                return Ok(output);
            }
            tokio::time::sleep(Duration::from_millis(wait)).await;
        }
        self.run(command()).await
    }
}

/// Reads one stream of git to its end, or as far as it got.
struct Drain {
    read: Arc<Mutex<Vec<u8>>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drain {
    fn start(stream: Option<impl AsyncRead + Unpin + Send + 'static>) -> Self {
        let read = Arc::new(Mutex::new(Vec::new()));
        let task = stream.map(|mut stream| {
            let read = read.clone();
            tokio::spawn(async move {
                let mut chunk = vec![0; 16 * 1024];
                while let Ok(count @ 1..) = stream.read(&mut chunk).await {
                    let mut read = read.lock().unwrap_or_else(PoisonError::into_inner);
                    // One byte over the limit says that something is missing.
                    let room = (MAX_OUTPUT + 1).saturating_sub(read.len());
                    read.extend_from_slice(&chunk[..count.min(room)]);
                }
            })
        });
        Self { read, task }
    }

    async fn end(self) -> Vec<u8> {
        if let Some(mut task) = self.task
            && tokio::time::timeout(DRAIN_TIMEOUT, &mut task)
                .await
                .is_err()
        {
            task.abort();
        }
        std::mem::take(&mut *self.read.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Asks git and what it started to end, so that it removes its locks. The
/// caller still owns the child, so the number is still its group's.
#[cfg(unix)]
fn ask_to_end(pid: Option<u32>) {
    if let Some(pid) = pid {
        // SAFETY: `pid` is an un-reaped child that leads its own session.
        unsafe {
            libc::kill(-(pid as libc::pid_t), libc::SIGTERM);
        }
    }
}

#[cfg(not(unix))]
fn ask_to_end(_pid: Option<u32>) {}
