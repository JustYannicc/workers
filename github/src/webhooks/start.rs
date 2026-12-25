//! The store as the worker finds it when it starts.

use super::wiring::{storage_task, validate_config};
use super::*;

/// Opens the store at the start, or says why it does not open. Without webhooks
/// a plain start opens and makes nothing: only what a previous process left
/// behind, a watch or a last notification.
pub(super) async fn store_at_start(config: &WebhookConfig) -> (OnceLock<Store>, Option<String>) {
    let own = config.clone();
    let opened = storage_task(async move {
        let path = &own.storage_path;
        if own.enabled {
            validate_config(&own)?;
            return Store::open(Path::new(path)).map(Some);
        }
        if !left_behind(Path::new(path)).map_err(|e| unopened(path, e))? {
            return Ok(None);
        }
        open(&own).map(Some)
    })
    .await;
    match opened {
        Ok(store) => (store.map(OnceLock::from).unwrap_or_default(), None),
        Err(e) => {
            tracing::error!(error = %e, path = %config.storage_path, "webhook storage unavailable; mutations disabled");
            (OnceLock::new(), Some(e.to_string()))
        }
    }
}

/// Opens the store of a worker without webhooks. The error of one that is there
/// says what to do about it.
pub(super) fn open(config: &WebhookConfig) -> Result<Store> {
    validate_config(config).map_err(|e| Failure::Settings(e.to_string()))?;
    let path = &config.storage_path;
    let stored = Path::new(path).try_exists().unwrap_or(true);
    Store::open(Path::new(path)).map_err(|e| match e {
        Failure::InUse(_) => e,
        e if stored => unopened(path, e),
        e => e,
    })
}

/// Whether the file at `path` holds something to go on with. One that cannot be
/// read counts as if it did, or its watches would end without a word. Opening
/// it then says what is wrong, or puts it right: only a writer can finish what
/// a killed process was writing, and bring an older file up to date.
fn left_behind(path: &Path) -> Result<bool> {
    if !path.try_exists()? {
        return Ok(false);
    }
    Ok(match Store::inspect(path) {
        Ok(d) => !d.watches.is_empty() || !d.jobs.is_empty(),
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "the stored watches cannot be read as they are; opening the store");
            true
        }
    })
}

/// What people read when the watches are there and cannot be reached.
fn unopened(path: &str, e: Failure) -> Failure {
    Failure::Unopened(format!(
        "the watches are stored in {path}, which cannot be opened ({e}). Nothing in it was changed, and this worker looks at none of its pull requests. Remove that cause, or move a backup into the place of a broken file, then call github::pr::watch or restart the worker. To start without these watches, move the file away first"
    ))
}
