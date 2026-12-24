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

/// `path` from the last line on: what the agent may know.
pub fn since_line(path: &[LoadedEntry]) -> &[LoadedEntry] {
    let line = path.iter().rposition(|entry| {
        entry
            .custom
            .as_ref()
            .is_some_and(|custom| custom.custom_type == COMPACTION && is_line(&custom.data))
    });
    &path[line.map_or(0, |at| at + 1)..]
}
