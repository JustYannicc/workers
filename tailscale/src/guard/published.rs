//! The routes this worker published itself, so `serve::reset` removes those and nothing else.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::functions::share::ShareMode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub mode: ShareMode,
    pub port: u16,
    pub path: String,
    /// What the node listed as the route's target once it was published; empty when not
    /// known. A different target there later means other software replaced the route.
    #[serde(default)]
    pub target: String,
}

fn file() -> PathBuf {
    super::state_dir().join("published.json")
}

/// The routes recorded. No file is no routes; a file that cannot be read is an error, never
/// an empty record that the next write would save over the real one.
pub fn all() -> Result<Vec<Entry>, String> {
    let path = file();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            format!(
                "the record of published routes ({}) is unreadable: {e}",
                path.display()
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!(
            "the record of published routes ({}) is unreadable: {e}",
            path.display()
        )),
    }
}

fn save(entries: &[Entry]) -> Result<(), String> {
    let path = file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not keep the published routes: {e}"))?;
    }
    let text = serde_json::to_string_pretty(entries).expect("entries serialize");
    // Written beside it and renamed over it, so a crash never leaves half a record.
    let next = path.with_extension("json.next");
    std::fs::write(&next, text)
        .and_then(|()| std::fs::rename(&next, &path))
        .map_err(|e| format!("could not keep the published routes: {e}"))
}

/// One change of the record at a time, so two publishes at once both stay recorded.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn record(entry: Entry) -> Result<(), String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries: Vec<Entry> = all()?
        .into_iter()
        .filter(|e| !(e.port == entry.port && e.path == entry.path))
        .collect();
    entries.push(entry);
    save(&entries)
}

pub fn forget(port: u16, path: &str) -> Result<(), String> {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let entries: Vec<Entry> = all()?
        .into_iter()
        .filter(|e| !(e.port == port && e.path == path))
        .collect();
    save(&entries)
}
