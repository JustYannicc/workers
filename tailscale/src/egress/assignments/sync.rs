//! Keeps the launcher's file in step with the settings, and restarts each worker whose way out
//! changed, so it starts again inside (or outside) its route.
//!
//! A restart is pending until `compose::restart` answers that it happened: one that fails is
//! tried again on every later pass. Restarts run beside the pass, never inside it, so steering
//! the routes never waits on them.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use tokio::task::{JoinHandle, JoinSet};

use super::file::{self, AssignmentsFile};
use crate::api::EngineCall;
use crate::egress::config::EgressConfig;

/// Workers waiting for a restart, each with the number of the change that asked for it, so a
/// restart that began before a later change does not settle that one.
type Pending = Arc<Mutex<BTreeMap<String, u64>>>;

pub struct LaunchFile {
    path: PathBuf,
    /// What this process last wrote, `written_at` left out; `None` until the first write.
    written: Mutex<Option<AssignmentsFile>>,
    /// Why the last write failed, logged once until it changes.
    failed: Mutex<Option<String>>,
    pending: Pending,
    /// Counts the changes that asked for restarts.
    changes: Mutex<u64>,
    /// The restarts under way.
    restarting: Mutex<Option<JoinHandle<()>>>,
    /// Why each worker's last restart failed, logged once until it changes.
    restart_failed: Arc<Mutex<HashMap<String, String>>>,
}

impl LaunchFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            written: Mutex::new(None),
            failed: Mutex::new(None),
            pending: Arc::default(),
            changes: Mutex::new(0),
            restarting: Mutex::new(None),
            restart_failed: Arc::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The workers whose restart has not happened yet.
    pub fn pending(&self) -> Vec<String> {
        self.pending.lock().unwrap().keys().cloned().collect()
    }

    /// Writes the file when the settings differ from what this process last wrote (and once at
    /// start), marks every worker whose way out differs from the file it replaced as pending,
    /// and starts the pending restarts beside the pass when none are under way. A write that
    /// fails is tried again on the next pass.
    pub async fn sync(&self, settings: &EgressConfig, engine: &EngineCall) {
        self.write(settings);
        self.restart_pending(engine);
    }

    fn write(&self, settings: &EgressConfig) {
        let state_root = match ensure_state_root(&settings.state_root()) {
            Ok(root) => root,
            Err(error) => return self.write_failed(format!("the routes' state folder: {error}")),
        };
        let next = AssignmentsFile::from_settings(settings, state_root);
        if self.written.lock().unwrap().as_ref() == Some(&next) {
            return;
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
        // Ports launchers started from the file being replaced may still use.
        if let Some(before) = &before {
            stamped.retired_ports =
                stamped.retire_from(before, stamped.written_at, &self.pending());
        }
        if let Err(error) = file::write(&self.path, &stamped) {
            return self.write_failed(error.to_string());
        }
        self.failed.lock().unwrap().take();
        *self.written.lock().unwrap() = Some(next);
        let changed = stamped.changed_workers(before.as_ref());
        if !changed.is_empty() {
            let change = {
                let mut changes = self.changes.lock().unwrap();
                *changes += 1;
                *changes
            };
            let mut pending = self.pending.lock().unwrap();
            for worker in changed {
                pending.insert(worker, change);
            }
        }
    }

    fn write_failed(&self, error: String) {
        if self.failed.lock().unwrap().replace(error.clone()).as_ref() != Some(&error) {
            tracing::error!(%error, path = %self.path.display(), "could not write the egress assignments file; launchers read the old one");
        }
    }

    fn restart_pending(&self, engine: &EngineCall) {
        let mut restarting = self.restarting.lock().unwrap();
        if restarting.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        let asked: Vec<(String, u64)> = self
            .pending
            .lock()
            .unwrap()
            .iter()
            .map(|(worker, change)| (worker.clone(), *change))
            .collect();
        if asked.is_empty() {
            return;
        }
        let (engine, pending, failed) = (
            engine.clone(),
            self.pending.clone(),
            self.restart_failed.clone(),
        );
        *restarting = Some(tokio::spawn(async move {
            let mut restarts = JoinSet::new();
            for (worker, change) in asked {
                let engine = engine.clone();
                restarts.spawn(async move {
                    let answer = engine(
                        "compose::restart".to_string(),
                        json!({ "container": worker }),
                    )
                    .await;
                    (worker, change, answer)
                });
            }
            while let Some(done) = restarts.join_next().await {
                let Ok((worker, change, answer)) = done else {
                    continue;
                };
                match answer {
                    Ok(_) => {
                        let mut pending = pending.lock().unwrap();
                        if pending.get(&worker) == Some(&change) {
                            pending.remove(&worker);
                        }
                        failed.lock().unwrap().remove(&worker);
                        tracing::info!(worker, "restarted: its egress assignment changed");
                    }
                    Err(error) => {
                        let previous = failed.lock().unwrap().insert(worker.clone(), error.clone());
                        if previous.as_ref() != Some(&error) {
                            tracing::warn!(
                                worker,
                                %error,
                                "its egress assignment changed, but it could not be restarted; it keeps its old way out, and the restart is tried again on the next pass"
                            );
                        }
                    }
                }
            }
        }));
    }

    /// Waits for the restarts under way, if any.
    pub async fn settled(&self) {
        let task = self.restarting.lock().unwrap().take();
        if let Some(task) = task {
            let _ = task.await;
        }
    }
}

/// Creates the routes' state folder, readable by this user only, and gives its absolute path:
/// the launcher masks it in every routed worker's namespace, which needs it to exist.
fn ensure_state_root(root: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700))?;
    }
    root.canonicalize()
}
