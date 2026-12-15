//! Keeps the launcher's file in step with the settings, and restarts each worker whose way out
//! changed, so it starts again inside (or outside) its route.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use super::file::{self, AssignmentsFile};
use crate::api::EngineCall;
use crate::egress::config::EgressConfig;

pub struct LaunchFile {
    path: PathBuf,
    /// What this process last wrote, `written_at` left out; `None` until the first write.
    written: Mutex<Option<AssignmentsFile>>,
    /// Why the last write failed, logged once until it changes.
    failed: Mutex<Option<String>>,
}

impl LaunchFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            written: Mutex::new(None),
            failed: Mutex::new(None),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes the file when the settings differ from what this process last wrote (and once at
    /// start), then asks Compose to restart every worker whose way out differs from the file it
    /// replaced. Best effort: a write that fails is tried again on the next pass, a restart
    /// that fails is logged. Returns the workers it asked to restart.
    pub async fn sync(&self, settings: &EgressConfig, engine: &EngineCall) -> Vec<String> {
        let next = AssignmentsFile::from_settings(settings);
        if self.written.lock().unwrap().as_ref() == Some(&next) {
            return Vec::new();
        }
        let before = match file::read(&self.path) {
            Ok(before) => before,
            Err(error) => {
                tracing::warn!(%error, "replacing an unreadable egress assignments file");
                None
            }
        };
        let mut stamped = next.clone();
        stamped.written_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Err(error) = file::write(&self.path, &stamped) {
            let error = error.to_string();
            if self.failed.lock().unwrap().replace(error.clone()).as_ref() != Some(&error) {
                tracing::error!(%error, path = %self.path.display(), "could not write the egress assignments file; launchers read the old one");
            }
            return Vec::new();
        }
        self.failed.lock().unwrap().take();
        *self.written.lock().unwrap() = Some(next);
        let changed = stamped.changed_workers(before.as_ref());
        for worker in &changed {
            let answer = engine(
                "compose::restart".to_string(),
                json!({ "container": worker }),
            )
            .await;
            match answer {
                Ok(_) => tracing::info!(worker, "restarted: its egress assignment changed"),
                Err(error) => tracing::warn!(
                    worker,
                    %error,
                    "its egress assignment changed, but it could not be restarted; it keeps its old way out until it restarts"
                ),
            }
        }
        changed
    }
}
