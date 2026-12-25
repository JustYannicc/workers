//! Files in a commit that nobody chose: a hook added them, or git took away
//! what stood in the way of a new file.
//!
//! The commit stays, so what was found is noted in the clone, and every push of
//! it stops until a person says yes. A commit is known by the time its author
//! made it, which an amended, rebased or renamed one keeps.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::checkout::Checkout;
use super::git::{git, log};
use super::settings::Settings;

pub(super) const NOTES: &str = "iiipublish.unexpected";
/// Bytes of names in one note. With more, every file of the commit counts.
const MAX_NOTED: usize = 32 * 1024;

/// Those in the commits that the push remote doesn't have yet.
#[derive(Default)]
pub(super) struct Unexpected {
    pub files: Vec<String>,
    /// The commits they are in.
    times: BTreeSet<String>,
}

impl Unexpected {
    pub async fn read(
        checkout: &Checkout,
        settings: &Settings,
        head: &str,
        remote: &str,
    ) -> Result<Self, String> {
        let notes: Vec<(&str, Value)> = settings
            .unexpected()
            .iter()
            .filter_map(|note| note.split_once(' '))
            .filter_map(|(time, names)| Some((time, serde_json::from_str(names).ok()?)))
            .collect();
        if notes.is_empty() {
            return Ok(Self::default());
        }
        let there = format!("--glob=refs/remotes/{remote}");
        let list = log(&[
            "-z",
            "--name-only",
            "--no-renames",
            "--ignore-submodules=none",
            "--format=%x01%at",
            head,
            "--not",
            &there,
        ]);
        let list = checkout.git.read(list).await?.text();
        let mut files = BTreeSet::new();
        let mut times = BTreeSet::new();
        for (time, name) in files_by_time(&list) {
            let is_noted = notes.iter().any(|(noted, names)| {
                *noted == time
                    && names
                        .as_array()
                        .is_none_or(|names| names.iter().any(|noted| noted.as_str() == Some(name)))
            });
            if is_noted {
                files.insert(name.to_string());
                times.insert(time.to_string());
            }
        }
        Ok(Self {
            files: files.into_iter().collect(),
            times,
        })
    }

    /// They are pushed: nothing is left to say yes to.
    pub async fn forget(&self, checkout: &Checkout) -> Result<(), String> {
        for time in &self.times {
            let these = format!("^{time} ");
            checkout
                .git
                .write(|| git(&["config", "--unset-all", NOTES, &these]))
                .await?;
        }
        Ok(())
    }
}

/// Notes `files` of the new `commit`.
pub(super) async fn note(
    checkout: &Checkout,
    commit: &str,
    files: &[String],
) -> Result<(), String> {
    let time = log(&["--max-count=1", "--format=%at", commit, "--"]);
    let time = checkout.git.read(time).await?.line();
    let names = json!(files).to_string();
    let names = if names.len() > MAX_NOTED {
        json!("all").to_string()
    } else {
        names
    };
    let note = format!("{time} {names}");
    let noted = checkout
        .git
        .write(|| git(&["config", "--add", NOTES, &note]))
        .await?;
    if noted.ok() { Ok(()) } else { Err(noted.why()) }
}

/// Each file of a `git log -z --name-only --format=%x01%at`, with the time of
/// its commit.
fn files_by_time(list: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut time = "";
    let mut is_first = false;
    for entry in list.split('\0') {
        if let Some(at) = entry.strip_prefix('\u{1}') {
            (time, is_first) = (at, true);
            continue;
        }
        // git puts a line's end before the first name of a commit.
        let name = match entry.strip_prefix('\n') {
            Some(name) if is_first => name,
            _ => entry,
        };
        is_first = false;
        if !name.is_empty() {
            found.push((time, name));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_read_by_its_commits() {
        let list = "\u{1}20\0\nz\0\u{1}15\0\u{1}10\0\n\nodd\nname\0q\0";
        assert_eq!(
            files_by_time(list),
            [("20", "z"), ("10", "\nodd\nname"), ("10", "q")]
        );
        assert!(files_by_time("").is_empty());
    }
}
