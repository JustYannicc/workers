//! A fresh session in a chat that goes on: everything stays on screen, and
//! the agent starts with nothing that was said before.
//!
//! One entry in the transcript draws the line. It is a `compaction` record
//! with an empty summary and no kept tail, marked `cleared`: every reader of
//! the path opens its window behind such a record already, a fork takes it
//! along, going back to a message before it leaves it behind, and a harness
//! from before this module honours it too.

use serde_json::{Value, json};

use crate::clients::session::LoadedEntry;
use crate::context_path::COMPACTION;
use crate::deps::Deps;
use crate::error::HarnessError;

const CLEARED: &str = "cleared";

/// The data of the entry that draws the line.
pub fn line(now_ms: i64) -> Value {
    json!({
        "summary": "",
        "tail_start_entry_id": null,
        "trigger": "clear",
        "timestamp": now_ms,
        CLEARED: true,
    })
}

/// Whether a `compaction` record's data draws the line instead of summing up
/// what came before.
pub fn is_line(data: &Value) -> bool {
    data[CLEARED] == true
}

/// The data of `entry`, when it is a line.
fn line_of(entry: &LoadedEntry) -> Option<&Value> {
    let custom = entry.custom.as_ref()?;
    (custom.custom_type == COMPACTION && is_line(&custom.data)).then_some(&custom.data)
}

/// `path` from the last line on: what the agent may know.
pub fn since_line(path: &[LoadedEntry]) -> &[LoadedEntry] {
    let line = path.iter().rposition(|entry| line_of(entry).is_some());
    &path[line.map_or(0, |at| at + 1)..]
}

/// Whether a line was drawn on `path` after `at_ms`. Not only the latest
/// `compaction` record: the fresh session may have been compacted since.
fn drawn_after(path: &[LoadedEntry], at_ms: i64) -> bool {
    path.iter()
        .filter_map(line_of)
        .filter_map(|line| line["timestamp"].as_i64())
        .any(|drawn| drawn >= at_ms)
}

/// Refuses to run a turn again that started at `started_at`, before the
/// person started a fresh session: its message stands above the line, and
/// the agent would work on something it was made to forget.
pub(crate) async fn refuse_turn_before_line(
    deps: &Deps,
    session_id: &str,
    started_at: i64,
) -> Result<(), HarnessError> {
    let session = deps.session().await;
    let path = session.messages_without_images(session_id).await?;
    if drawn_after(&path, started_at) {
        return Err(crate::accounts::nothing_to_retry(session_id));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_counts_only_for_what_came_before_it() {
        let entry = |id: &str, data: Value| -> LoadedEntry {
            let custom = json!({ "custom_type": COMPACTION, "data": data });
            serde_json::from_value(json!({ "entry_id": id, "custom": custom })).unwrap()
        };
        let summary = json!({ "summary": "s", "tail_start_entry_id": null, "timestamp": 90 });
        // The fresh session was compacted since.
        let path = [entry("l1", line(50)), entry("c1", summary.clone())];
        assert!(drawn_after(&path, 40) && drawn_after(&path, 50));
        assert!(!drawn_after(&path, 60));
        assert!(!drawn_after(&[entry("c1", summary)], 40));
    }
}
