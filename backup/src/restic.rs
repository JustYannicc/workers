//! Never include subprocess output in an engine reply. Restic receives its
//! repository password on a private pipe, separate from every command line.
use crate::{
    CHECK_FAILED, Host, Settings, Status, ensure_running, keys::Credentials, now, save, snapshot,
};
use anyhow::{Result, anyhow, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

mod profile;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Online,
    Prepare,
    Finish,
}

pub fn repository_id(location: &str) -> String {
    format!("{:x}", Sha256::digest(location.as_bytes()))
}

/// Ask first, so restic can remove its repository lock, then insist.
fn end(child: &mut Child) {
    // SAFETY: the child is not reaped yet, so its PID cannot have been reused.
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    for _ in 0..30 {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The tag of a snapshot whose restore has not been checked, or failed.
const UNVERIFIED: &str = "iii-unverified";

/// Fails with exit code 10 if there is no repository. Without `--no-lock` it
/// would also fail on the lock of a killed restic, before `unlock` can run.
const EXISTS: [&str; 3] = ["cat", "config", "--no-lock"];

/// The longest one restic command or source preparation may take. It only
/// ends a job that hangs, so a first upload over a slow line must fit.
const LIMIT: Duration = Duration::from_secs(12 * 3600);

/// Wait for `child`, and end it once `check` fails.
fn wait(child: &mut Child, check: impl Fn() -> Result<()>) -> Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let checked = check().and_then(|()| {
            ensure!(start.elapsed() < LIMIT, "deadline");
            Ok(())
        });
        if let Err(error) = checked {
            end(child);
            return Err(error);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub struct Repository<'a> {
    pub host: &'a Host,
    pub location: String,
    pub auth: &'a Credentials,
}

impl Repository<'_> {
    fn call(&self, args: &[&str]) -> Result<Option<Vec<u8>>> {
        let mut cmd = Command::new(&self.host.restic);
        cmd.env_clear();
        for key in [
            "PATH",
            "HOME",
            "SSH_AUTH_SOCK",
            "TMPDIR",
            "SSL_CERT_FILE",
            "AWS_DEFAULT_REGION",
        ] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        // The output goes to a file. Sixty progress lines a second would fill it.
        cmd.env("RESTIC_PROGRESS_FPS", "0.1");
        let credentials = self
            .auth
            .aws
            .as_ref()
            .map(|(id, secret)| profile::Profile::attach(&mut cmd, &self.host.home, id, secret))
            .transpose()?;
        if self.location.starts_with("sftp:") {
            cmd.args([
                "-o",
                "sftp.args=-oBatchMode=yes -oStrictHostKeyChecking=yes",
            ]);
        }
        cmd.args([
            "--json",
            "--repo",
            &self.location,
            "--password-file",
            "/dev/stdin",
        ])
        .args(args)
        .current_dir(if args.first() == Some(&"backup") {
            self.host.home.join("staged")
        } else {
            self.host.home.clone()
        })
        .stdin(Stdio::piped())
        .stderr(Stdio::null());
        let output = tempfile::tempfile_in(&self.host.home)?;
        cmd.stdout(output.try_clone()?);
        // A repository whose creation was cut short has a key and no config, and
        // restic then refuses to create or open it. So a stop, which Compose
        // sends to the whole process group, must not reach this one command.
        let creates = args == ["init"];
        if creates {
            cmd.process_group(0);
        }
        let mut child = cmd.spawn()?;
        let sent = writeln!(child.stdin.take().unwrap(), "{}", self.auth.password);
        let status = wait(&mut child, || {
            if !creates {
                ensure_running()?;
            }
            credentials.as_ref().map_or(Ok(()), |p| p.serve())
        })?;
        sent?;
        if status.code() == Some(10) && args == EXISTS {
            return Ok(None);
        }
        ensure!(status.success(), "restic operation failed");
        use std::io::{Read, Seek, SeekFrom};
        let mut file = output;
        let mut data = Vec::new();
        file.seek(SeekFrom::End(-(file.metadata()?.len().min(65536) as i64)))?;
        file.read_to_end(&mut data)?;
        Ok(Some(data))
    }

    /// Remove the lock of a restic that was killed, which would block others.
    /// Restic keeps those whose process may still run.
    fn unlock(&self) -> Result<()> {
        self.call(&["unlock"])?;
        Ok(())
    }

    /// Save the staged copy. The snapshot is `UNVERIFIED` until `verified`.
    fn backup(&self) -> Result<(String, u64)> {
        if self.call(&EXISTS)?.is_none() {
            self.call(&["init"])?;
        }
        self.unlock()?;
        let bytes = self
            .call(&["backup", "--force", "--tag", UNVERIFIED, "."])?
            .unwrap();
        let last = bytes
            .split(|b| *b == b'\n')
            .rfind(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("no summary"))?;
        let summary: Value = serde_json::from_slice(last)?;
        let id = summary["snapshot_id"]
            .as_str()
            .ok_or_else(|| anyhow!("missing snapshot"))?;
        let size = summary["total_bytes_processed"]
            .as_u64()
            .ok_or_else(|| anyhow!("missing size"))?;
        Ok((id.to_owned(), size))
    }

    /// Give a snapshot its lasting tag. Restic saves it under a new ID.
    fn verified(&self, id: &str, tag: &str) -> Result<String> {
        let bytes = self.call(&["tag", "--set", tag, id])?.unwrap();
        bytes
            .split(|b| *b == b'\n')
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .find(|line| line["old_snapshot_id"] == id)
            .and_then(|line| line["new_snapshot_id"].as_str().map(str::to_owned))
            .ok_or_else(|| anyhow!("snapshot not tagged"))
    }

    pub fn rehearse(&self, id: &str) -> Result<()> {
        ensure!(
            id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid snapshot"
        );
        let scratch = tempfile::tempdir_in(&self.host.home)?;
        self.call(&[
            "restore",
            id,
            // Restic keeps directory listings in a cache on this machine. Reading
            // them there would hide damage to those in the repository.
            "--no-cache",
            "--verify",
            "--target",
            scratch
                .path()
                .to_str()
                .ok_or_else(|| anyhow!("invalid restore path"))?,
        ])?;
        snapshot::validate(scratch.path())?;
        Ok(())
    }

    pub fn recheck(&self, mut status: Status) -> Result<Status> {
        // Another worker that starts now would sweep the scratch copy.
        let _lock = self.host.lock()?;
        ensure!(
            status.repository_id == repository_id(&self.location),
            "backup repository changed"
        );
        self.unlock()?;
        self.rehearse(&status.snapshot)?;
        // A restore of an older copy cannot repair a newer failed backup, only
        // an earlier check that failed.
        if status.failure.as_deref() == Some(CHECK_FAILED) {
            status.failure = None;
        }
        status.last_verified = now();
        status.running = false;
        Ok(status)
    }

    pub fn run(&self, settings: &Settings, mode: Mode, status: Status) -> Result<Status> {
        let _lock = self.host.lock()?;
        snapshot::sweep(self.host)?;
        let result = self.attempt(settings, mode, status);
        if result.is_err() {
            let _ = snapshot::discard(self.host);
        }
        result
    }

    fn attempt(&self, settings: &Settings, mode: Mode, mut status: Status) -> Result<Status> {
        let stopped = mode == Mode::Finish;
        let tag = if stopped {
            "iii-coordinated"
        } else {
            "iii-online"
        };
        let fingerprint = repository_id(&self.location);
        if fingerprint != status.repository_id {
            ensure!(!stopped, "backup repository changed");
            status.checkpoint = 0;
            status.checkpoint_ms = 0;
            status.coordinated_snapshot.clear();
            status.repository_id = fingerprint;
        }
        let staged = self.host.home.join("staged");
        let attempt = now();
        if !stopped {
            if let Some(program) = &self.host.prepare {
                ensure!(program.is_absolute(), "expected an absolute program");
                let mut child = Command::new(program)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()?;
                ensure!(
                    wait(&mut child, ensure_running)?.success(),
                    "source preparation failed"
                );
            }
            status.left_out = snapshot::stage(self.host)?;
        } else {
            let (prepared_id, stamp, ms): (String, u64, u64) =
                serde_json::from_slice(&fs::read(staged.join("checkpoint.json"))?)?;
            ensure!(
                prepared_id == status.snapshot && stamp >= status.last_backup && stamp <= attempt,
                "stale checkpoint"
            );
            status.checkpoint = stamp;
            status.checkpoint_ms = ms;
        }
        let (id, bytes) = self.backup()?;
        self.rehearse(&id)?;
        // Only now, so that retention never keeps a snapshot that does not
        // restore in place of one that does.
        let id = self.verified(&id, tag)?;
        if stopped {
            // The files date from the preparation, so `last_backup` stays.
            status.coordinated_snapshot = id.clone();
        } else {
            status.last_backup = attempt;
        }
        status.bytes = bytes;
        status.snapshot = id;
        status.last_verified = now();
        status.local_only = settings.destination == "local";
        status.running = false;
        status.failure = None;
        // Do not delete any previous recovery point until this restore passes.
        self.call(&["forget", "--tag", UNVERIFIED, "--unsafe-allow-remove-all"])?;
        let days = settings.keep_days.to_string();
        self.call(&[
            "forget",
            "--tag",
            tag,
            // One series per tag, also after the host or the folder is renamed.
            "--group-by",
            "",
            "--keep-last",
            "3",
            "--keep-daily",
            &days,
            "--prune",
        ])?;
        save(&self.host.home.join("status.json"), &status)?;
        if mode == Mode::Prepare {
            save(&self.host.home.join("armed"), &(&status.snapshot, now()))?;
        } else {
            snapshot::clear(self.host)?;
        }
        Ok(status)
    }
}
