//! What would be committed: the changed files, one name for exactly this state
//! of them, and those among them that nobody meant to commit.

use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use super::checkout::{Checkout, status};
use super::lines::Lines;
use super::secrets::{holds_a_secret, named_like_a_secret};
use super::wire::{Changes, Stop, StopCode};

/// Names in an answer. The count is always the full one.
const MAX_NAMES: usize = 200;
/// A file over this is rarely meant to be in a repository. Its content isn't
/// read either: its size and time stand for it.
const LARGE: u64 = 10 * 1024 * 1024;
const START: usize = 4 * 1024;

pub(super) struct File {
    /// Its name as git has it, from the checkout's top.
    pub raw: Vec<u8>,
    /// The same to show, and to name it in a call.
    pub name: String,
    how: How,
    concern: Option<Concern>,
    hurdle: Option<Hurdle>,
}

/// How git lists a file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Changed,
    /// It is staged that the file goes.
    Removed,
    InConflict,
    /// git doesn't know it yet.
    New,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Concern {
    Secret,
    Large,
}

/// What a commit of some files can't express, so that it would do something
/// else than what is there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hurdle {
    /// Staged to be removed, but still there: it would be added again.
    Kept,
    /// Only the case of its name is another one, on a disk that doesn't tell
    /// them apart.
    Renamed,
    /// It was a file and is a folder, or the other way round.
    Swapped,
}

pub(super) struct Changed {
    pub files: Vec<File>,
    /// git can't commit before a person settled these.
    pub conflicts: bool,
    /// Names the files' state, whatever is staged and checked out.
    pub state: String,
    added: u64,
    removed: u64,
}

impl Changed {
    pub async fn read(checkout: &Checkout) -> Result<Self, String> {
        let mut files = listed(&status(checkout).await?);
        let conflicts = files.iter().any(|file| file.how == How::InConflict);
        let lines = if files.iter().any(|file| !file.is_new()) {
            Lines::since_last_commit(checkout).await?
        } else {
            Lines::default()
        };
        // What is only staged, while the file itself is as in the last commit,
        // is nothing that a commit of the file would hold.
        files.retain(|file| {
            matches!(file.how, How::New | How::InConflict) || lines.files.contains(&file.raw)
        });
        let top = checkout.top.clone();
        let (files, state, new_lines) = tokio::task::spawn_blocking(move || examined(&top, files))
            .await
            .map_err(|error| format!("the changed files can't be read: {error}"))?;
        Ok(Self {
            files,
            conflicts,
            state,
            added: lines.added + new_lines,
            removed: lines.removed,
        })
    }

    /// Names this state together with what is checked out.
    pub fn fingerprint(&self, branch: Option<&str>, head: Option<&str>) -> String {
        let mut hash = Sha256::new();
        for part in [branch.unwrap_or(""), head.unwrap_or(""), &self.state] {
            put(&mut hash, part.as_bytes());
        }
        short(hash)
    }

    pub fn wire(&self, branch: Option<&str>, head: Option<&str>) -> Changes {
        Changes {
            count: self.files.len(),
            files: self
                .files
                .iter()
                .take(MAX_NAMES)
                .map(|file| file.name.clone())
                .collect(),
            added: self.added,
            removed: self.removed,
            fingerprint: self.fingerprint(branch, head),
        }
    }

    /// The files to commit: those named, or all of them.
    pub fn chosen(&self, names: Option<&[String]>) -> Result<Vec<&File>, Box<Stop>> {
        let Some(names) = names else {
            return Ok(self.files.iter().collect());
        };
        let names: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        let chosen: Vec<&File> = self
            .files
            .iter()
            .filter(|file| names.contains(file.name.as_str()))
            .collect();
        let known: BTreeSet<&str> = chosen.iter().map(|file| file.name.as_str()).collect();
        let unknown: Vec<String> = names
            .difference(&known)
            .map(|name| name.to_string())
            .collect();
        if unknown.is_empty() {
            return Ok(chosen);
        }
        let mut stop = Stop::new(
            StopCode::ChangedMeanwhile,
            format!("Not among the changed files any more: {}.", some(&unknown)),
        );
        stop.files = unknown;
        Err(Box::new(stop))
    }
}

/// The stop for those of `files` that nobody meant to commit.
pub(super) fn sensitive<'a>(files: impl IntoIterator<Item = &'a File>) -> Option<Stop> {
    let (mut secret, mut large) = (Vec::new(), Vec::new());
    for file in files {
        match file.concern {
            Some(Concern::Secret) => secret.push(file.name.clone()),
            Some(Concern::Large) => large.push(file.name.clone()),
            None => {}
        }
    }
    let mut said = Vec::new();
    if !secret.is_empty() {
        said.push(format!("Looks like a secret: {}.", some(&secret)));
    }
    if !large.is_empty() {
        said.push(format!("Larger than 10 MB: {}.", some(&large)));
    }
    if said.is_empty() {
        return None;
    }
    let mut stop = Stop::new(StopCode::SensitiveFiles, said.join(" "));
    stop.files = [secret, large].concat();
    Some(stop)
}

/// The stop for those of `files` that a commit can't express. `all` are all the
/// changed ones: a file in a folder that was a file takes that one with it.
pub(super) fn tangled(files: &[&File], all: &[File]) -> Option<Stop> {
    let is_under = |file: &File, folder: &File| {
        file.raw
            .strip_prefix(folder.raw.as_slice())
            .is_some_and(|rest| rest.starts_with(b"/"))
    };
    let named = |hurdle: Hurdle| -> Vec<String> {
        all.iter()
            .filter(|one| one.hurdle == Some(hurdle))
            .filter(|one| {
                files.iter().any(|file| {
                    file.raw == one.raw || (hurdle == Hurdle::Swapped && is_under(file, one))
                })
            })
            .map(|one| one.name.clone())
            .collect()
    };
    let mut said = Vec::new();
    let mut names = Vec::new();
    for (hurdle, what) in [
        (
            Hurdle::Swapped,
            "A file and a folder took each other's place",
        ),
        (Hurdle::Kept, "Staged to be removed, but still there"),
        (Hurdle::Renamed, "Renamed only in upper and lower case"),
    ] {
        let these = named(hurdle);
        if !these.is_empty() {
            said.push(format!("{what}: {}.", some(&these)));
            names.extend(these);
        }
    }
    if said.is_empty() {
        return None;
    }
    said.push("Commit that by hand first.".to_string());
    let mut stop = Stop::new(StopCode::CommitFailed, said.join(" "));
    stop.files = names;
    Some(stop)
}

impl File {
    /// Whether git has to be told of it before it can be committed.
    pub fn is_new(&self) -> bool {
        self.how == How::New
    }

    /// Whether its content may be shown to a model. One that is removed has
    /// no concern any more, and still a content.
    pub fn is_plain(&self) -> bool {
        self.concern.is_none() && !named_like_a_secret(&self.name)
    }
}

/// The first few of `names`, for a sentence.
pub(super) fn some(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let first = names[..names.len().min(SHOWN)].join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}

/// The files in `git status --porcelain=v2 -z`. A folder in it is another
/// repository inside this one, such as a worktree: never something to commit
/// from here.
fn listed(status: &[u8]) -> Vec<File> {
    let mut files: Vec<File> = status
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let (fields, how) = match (entry.first()?, entry.get(2..4)) {
                // Added and removed again: nothing that a commit would hold.
                (b'1', Some(b"AD")) => return None,
                (b'1', Some([b'D', _])) => (8, How::Removed),
                (b'1', _) => (8, How::Changed),
                (b'u', _) => (10, How::InConflict),
                (b'?', _) => (1, How::New),
                _ => return None,
            };
            let raw = entry
                .splitn(fields + 1, |byte| *byte == b' ')
                .nth(fields)?
                .to_vec();
            (!raw.ends_with(b"/")).then(|| File {
                name: String::from_utf8_lossy(&raw).into_owned(),
                raw,
                how,
                concern: None,
                hurdle: None,
            })
        })
        .collect();
    files.sort_by(|a, b| a.raw.cmp(&b.raw));
    // git lists one that is staged to be removed and still there twice, the new
    // one last.
    files.dedup_by(|later, first| later.raw == first.raw);
    files
}

/// Looks at every file once: what it holds goes into the state, a new one's
/// lines are counted, and one that shouldn't be there is marked. Also gives the
/// number of new lines.
fn examined(top: &Path, mut files: Vec<File>) -> (Vec<File>, String, u64) {
    let mut hash = Sha256::new();
    let mut new_lines = 0;
    let folders: HashSet<Vec<u8>> = files
        .iter()
        .filter(|file| !file.is_new())
        .flat_map(|file| folders_of(&file.raw))
        .map(<[u8]>::to_vec)
        .collect();
    let there: HashSet<String> = files
        .iter()
        .filter(|file| file.how != How::Removed)
        .map(|file| file.name.to_lowercase())
        .collect();
    for file in &mut files {
        put(&mut hash, &file.raw);
        let path = top.join(os_name(&file.raw));
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            put(&mut hash, b"gone");
            continue;
        };
        if file.how == How::Removed {
            file.hurdle = Some(if there.contains(&file.name.to_lowercase()) {
                Hurdle::Renamed
            } else {
                Hurdle::Kept
            });
        }
        if file.is_new() && folders.contains(&file.raw) {
            file.hurdle = Some(Hurdle::Swapped);
        }
        if meta.is_symlink() {
            // git commits where it points to, not what is there.
            let target = std::fs::read_link(&path).unwrap_or_default();
            put(&mut hash, b"link");
            put(&mut hash, target.as_os_str().as_encoded_bytes());
            continue;
        }
        if meta.is_dir() {
            if !path.join(".git").exists() {
                file.hurdle = Some(Hurdle::Swapped);
            }
            put(&mut hash, b"repository");
            put(&mut hash, checked_out(&path).as_bytes());
            continue;
        }
        let kind: &[u8] = if runs(&meta) { b"program" } else { b"file" };
        put(&mut hash, kind);
        let seen = if meta.is_file() && meta.len() <= LARGE {
            read(&path, &mut hash)
        } else {
            let changed = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |age| age.as_nanos());
            put(&mut hash, format!("{} {changed}", meta.len()).as_bytes());
            None
        };
        if file.is_new() {
            new_lines += seen.as_ref().map_or(0, |seen| seen.lines);
        }
        file.concern = if named_like_a_secret(&file.name) || seen.is_some_and(|seen| seen.is_secret)
        {
            Some(Concern::Secret)
        } else if meta.len() > LARGE {
            Some(Concern::Large)
        } else {
            None
        };
    }
    (files, short(hash), new_lines)
}

struct Seen {
    lines: u64,
    is_secret: bool,
}

fn read(path: &Path, hash: &mut Sha256) -> Option<Seen> {
    let mut content = Vec::new();
    // It can grow while it is read.
    std::fs::File::open(path)
        .ok()?
        .take(LARGE + 1)
        .read_to_end(&mut content)
        .ok()?;
    put(hash, &content);
    let start = &content[..content.len().min(START)];
    let lines = if start.contains(&0) {
        0
    } else {
        let ends = content.iter().filter(|byte| **byte == b'\n').count() as u64;
        ends + u64::from(content.last().is_some_and(|last| *last != b'\n'))
    };
    Some(Seen {
        lines,
        is_secret: holds_a_secret(start),
    })
}

/// The folders a file is in, by their names from the checkout's top.
fn folders_of(raw: &[u8]) -> impl Iterator<Item = &[u8]> {
    raw.iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'/')
        .map(move |(at, _)| &raw[..at])
}

/// The commit of a repository inside this one.
fn checked_out(folder: &Path) -> String {
    let Some(layout) = crate::git_events::discover(folder) else {
        return String::new();
    };
    let head = std::fs::read_to_string(layout.git_dir.join("HEAD")).unwrap_or_default();
    match head.trim().strip_prefix("ref: ") {
        Some(branch) => std::fs::read_to_string(layout.common_dir.join(branch)).unwrap_or(head),
        None => head,
    }
}

/// With its length, so that two parts can't be read as others.
fn put(hash: &mut Sha256, part: &[u8]) {
    hash.update((part.len() as u64).to_le_bytes());
    hash.update(part);
}

fn short(hash: Sha256) -> String {
    let hex = format!("{:x}", hash.finalize());
    hex[..32].to_string()
}

#[cfg(unix)]
fn os_name(raw: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(raw))
}

#[cfg(not(unix))]
fn os_name(raw: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(raw).into_owned())
}

#[cfg(unix)]
fn runs(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn runs(_meta: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_is_read_by_its_fields() {
        let status = b"1 .M N... 100644 100644 100644 aa bb a b.txt\0\
            1 AD N... 000000 100644 000000 aa bb never\0\
            u UU N... 100644 100644 100644 100644 aa bb cc both\0\
            ? -lead\0? new\nline\0? other/checkout/\0";
        let files = listed(status);
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["-lead", "a b.txt", "both", "new\nline"]);
        assert!(files[2].how == How::InConflict);
        assert_eq!(files.iter().filter(|file| file.is_new()).count(), 2);
        // Staged to be removed, and still there.
        let twice = b"1 D. N... 100644 000000 000000 aa bb kept\0? kept\0";
        let files = listed(twice);
        assert!(files.len() == 1 && files[0].how == How::Removed);
    }

    #[test]
    fn a_rename_in_case_alone_is_called_one() {
        let top = tempfile::tempdir().unwrap();
        for name in ["Foo", "foo", "kept"] {
            std::fs::write(top.path().join(name), "x").unwrap();
        }
        let status = b"1 D. N... 100644 000000 000000 aa bb Foo\0\
            1 A. N... 000000 100644 100644 aa bb foo\0\
            1 D. N... 100644 000000 000000 aa bb kept\0";
        let (files, _, _) = examined(top.path(), listed(status));
        let stop = tangled(&files.iter().collect::<Vec<_>>(), &files).unwrap();
        assert_eq!(
            stop.message,
            "Staged to be removed, but still there: kept. \
             Renamed only in upper and lower case: Foo. Commit that by hand first."
        );
        assert_eq!(stop.files, ["kept", "Foo"]);
    }

    #[test]
    fn a_file_is_in_all_its_folders() {
        let folders: Vec<&[u8]> = folders_of(b"a/b c/d").collect();
        assert_eq!(folders, [b"a".as_slice(), b"a/b c"]);
        assert_eq!(folders_of(b"a").count(), 0);
    }

    #[test]
    fn a_sentence_names_a_few() {
        let names: Vec<String> = (1..=7).map(|n| n.to_string()).collect();
        assert_eq!(some(&names[..2]), "1, 2");
        assert_eq!(some(&names), "1, 2, 3, 4, 5 and 2 more");
    }
}
