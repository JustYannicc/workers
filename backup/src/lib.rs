//! Instance snapshots. All paths except the approved repository selection
//! come from the host. Neither RPC inputs nor settings can select source files.
pub mod keys;
pub mod restic;
pub mod snapshot;

use anyhow::{Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static STOPPING: AtomicBool = AtomicBool::new(false);

/// Abandon the current job, so a stopped worker leaves no restic process and
/// no decrypted restore behind.
pub fn stop() {
    STOPPING.store(true, Ordering::Relaxed);
}
pub(crate) fn ensure_running() -> Result<()> {
    ensure!(!STOPPING.load(Ordering::Relaxed), "worker is stopping");
    Ok(())
}

#[derive(Clone, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Where to send backups. Use local for a second folder or an approved restic SFTP or S3 address.
    pub destination: String,
    /// Daily backup time on this computer (HH:MM). Leave blank for manual backups.
    pub daily_at: String,
    /// How many days of daily recovery points to keep. The latest three runs are always kept.
    pub keep_days: u16,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            destination: "local".into(),
            daily_at: "03:00".into(),
            keep_days: 14,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        ensure!((1..=3650).contains(&self.keep_days), "invalid retention");
        if !self.daily_at.is_empty() {
            let time = chrono::NaiveTime::parse_from_str(&self.daily_at, "%H:%M")?;
            ensure!(
                time.format("%H:%M").to_string() == self.daily_at,
                "expected HH:MM"
            );
        }
        Ok(())
    }
}

#[derive(Default, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(default)]
pub struct Status {
    pub running: bool,
    pub local_only: bool,
    pub last_attempt: u64,
    /// When the files of the last snapshot were copied. For a coordinated one
    /// that is when it was prepared.
    pub last_backup: u64,
    pub last_verified: u64,
    pub bytes: u64,
    pub snapshot: String,
    /// Capture time of the most recent coordinated recovery point, in Unix seconds.
    pub checkpoint: u64,
    pub coordinated_snapshot: String,
    pub repository_id: String,
    /// How long that capture took, in milliseconds.
    pub checkpoint_ms: u64,
    /// Browser profiles that were locked during the last backup, relative to
    /// `data`. The snapshot does not have them.
    pub left_out: Vec<String>,
    /// The last attempt checked an existing snapshot and took no backup.
    pub rehearsal: bool,
    /// Why the last backup, or a restore check after it, failed.
    pub failure: Option<String>,
}
impl Status {
    pub fn fail(&mut self) {
        self.running = false;
        if !self.rehearsal {
            self.failure = Some(BACKUP_FAILED.into());
        } else if self.failure.is_none() {
            // The failure of a backup outweighs that of a later check.
            self.failure = Some(CHECK_FAILED.into());
        }
    }
}
const BACKUP_FAILED: &str = "The last backup failed or was interrupted";
pub const CHECK_FAILED: &str = "The last restore check failed or was interrupted";

#[derive(Clone)]
pub struct Host {
    pub project: PathBuf,
    pub home: PathBuf,
    pub restic: PathBuf,
    pub extra: BTreeMap<String, PathBuf>,
    pub approved: Vec<String>,
    pub prepare: Option<PathBuf>,
    pub omit_buckets: Vec<String>,
}
impl Host {
    pub fn load() -> Result<Self> {
        let project = env::var_os("III_COMPOSE_DIR")
            .map(PathBuf::from)
            .unwrap_or(env::current_dir()?)
            .canonicalize()?;
        let home = env::var_os("BACKUP_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| project.join(".backup"));
        // Restic runs in other directories, so a relative path must not reach it.
        // A bare name is looked up on PATH.
        let mut restic = env::var_os("BACKUP_RESTIC")
            .map(PathBuf::from)
            .unwrap_or_else(|| "restic".into());
        if restic.components().count() > 1 {
            restic = project.join(restic);
        }
        let host = Self {
            project,
            home,
            restic,
            extra: serde_json::from_str(&env::var("BACKUP_EXTRA").unwrap_or_else(|_| "{}".into()))?,
            approved: serde_json::from_str(
                &env::var("BACKUP_DESTINATIONS").unwrap_or_else(|_| "[]".into()),
            )?,
            omit_buckets: serde_json::from_str(
                &env::var("BACKUP_OMIT_BUCKETS").unwrap_or_else(|_| "[]".into()),
            )?,
            prepare: env::var_os("BACKUP_PREPARE").map(PathBuf::from),
        };
        for (name, path) in &host.extra {
            ensure!(
                !name.is_empty()
                    && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                    && path.is_absolute(),
                "invalid extra source"
            );
        }
        for name in &host.omit_buckets {
            // An empty name would match every bucket.
            ensure!(
                Path::new(name).file_name() == Some(name.as_ref()),
                "invalid bucket name"
            );
        }
        ensure!(
            host.home.is_absolute(),
            "expected absolute working directory"
        );
        Ok(host)
    }

    pub fn repository(&self, setting: &Settings) -> Result<String> {
        setting.validate()?;
        let value = &setting.destination;
        if value == "local" {
            return Ok(self
                .home
                .join("repository")
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("invalid path"))?
                .into());
        }
        ensure!(
            self.approved.contains(value)
                && (value.starts_with("sftp:") || value.starts_with("s3:https://"))
                && !value.contains(['\n', '\r', ' ', '\t'])
                && !value.starts_with("sftp:-"),
            "unapproved backup destination"
        );
        Ok(value.clone())
    }

    pub fn initialize(&self) -> Result<()> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.home)?;
        let meta = self.home.symlink_metadata()?;
        ensure!(
            meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
            "backup folder must be private"
        );
        Ok(())
    }
    // The shutdown helper is a separate process. An in-memory mutex alone
    // cannot protect the staging area across a restart.
    pub fn lock(&self) -> Result<fs::File> {
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.home.join("lock"))?;
        file.try_lock()?;
        Ok(file)
    }
    pub fn status(&self) -> Result<Status> {
        let p = self.home.join("status.json");
        if !p.try_exists()? {
            return Ok(Status {
                local_only: true,
                ..Status::default()
            });
        }
        Ok(serde_json::from_slice(&fs::read(p)?)?)
    }
}
pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(file.as_file(), value)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
