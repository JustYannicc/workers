//! The store as the worker finds it when it starts.

use std::path::Path;
use std::sync::OnceLock;

use super::store::Store;
use super::wiring::{storage_task, validate_config};
use super::{Failure, Result, WebhookConfig};

/// Opens the store at the start, or says why it does not open. Without webhooks
/// a plain start opens and makes nothing: only what a previous process left
/// behind, a watch or a last notification.
pub(super) async fn store_at_start(config: &WebhookConfig) -> (OnceLock<Store>, Option<String>) {
    let own = config.clone();
    let opened = storage_task(async move {
        let path = Path::new(&own.storage_path);
        if !own.enabled && !left_behind(path)? {
            return Ok(None);
        }
        validate_config(&own)?;
        Store::open(path).map(Some)
    })
    .await;
    match opened {
        Ok(store) => (store.map(OnceLock::from).unwrap_or_default(), None),
        Err(e) => {
            let path = &config.storage_path;
            tracing::error!(error = %e, path = %path, "webhook storage unavailable; mutations disabled");
            let why = if config.enabled {
                e.to_string()
            } else {
                unopened(path, &e)
            };
            (OnceLock::new(), Some(why))
        }
    }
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
pub(super) fn unopened(path: &str, e: &Failure) -> String {
    format!(
        "the watches are stored in {path}, which cannot be opened ({e}). Nothing in it was changed, and this worker looks at none of its pull requests. Remove that cause, or put a backup in the place of a broken file, then call github::pr::watch or restart the worker. To start without these watches, move the file away first"
    )
}
