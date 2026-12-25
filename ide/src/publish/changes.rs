//! What would be committed: the changed files, one name for exactly this state
//! of them, and those among them that nobody meant to commit.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use super::checkout::{Checkout, status};
use super::git::look;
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
    untracked: bool,
    concern: Option<Concern>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Concern {
    Secret,
    Large,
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
        let (files, conflicts) = listed(&status(checkout).await?);
        let top = checkout.top.clone();
        let (files, state, new_lines) = tokio::task::spawn_blocking(move || examined(&top, files))
            .await
            .map_err(|error| format!("the changed files can't be read: {error}"))?;
        let (added, removed) = if files.iter().any(|file| !file.untracked) {
            tracked_lines(checkout).await?
        } else {
            (0, 0)
        };
        Ok(Self {
            files,
            conflicts,
            state,
            added: added + new_lines,
            removed,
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

impl File {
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

/// The files in `git status --porcelain=v2 -z`, and whether some are in
/// conflict. A folder in it is another repository inside this one, such as a
/// worktree: never something to commit from here.
fn listed(status: &[u8]) -> (Vec<File>, bool) {
    let mut conflicts = false;
    let mut files: Vec<File> = status
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let (fields, untracked) = match entry.first()? {
                // Added and removed again: nothing that a commit would hold.
                b'1' if entry.get(2..4) == Some(b"AD".as_slice()) => return None,
                b'1' => (8, false),
                b'u' => {
                    conflicts = true;
                    (10, false)
                }
                b'?' => (1, true),
                _ => return None,
            };
            let raw = entry
                .splitn(fields + 1, |byte| *byte == b' ')
                .nth(fields)?
                .to_vec();
            (!raw.ends_with(b"/")).then(|| File {
                name: String::from_utf8_lossy(&raw).into_owned(),
                raw,
                untracked,
                concern: None,
            })
        })
        .collect();
    files.sort_by(|a, b| a.raw.cmp(&b.raw));
    (files, conflicts)
}

/// Looks at every file once: what it holds goes into the state, a new one's
/// lines are counted, and one that shouldn't be there is marked. Also gives the
/// number of new lines.
fn examined(top: &Path, mut files: Vec<File>) -> (Vec<File>, String, u64) {
    let mut hash = Sha256::new();
    let mut new_lines = 0;
    for file in &mut files {
        put(&mut hash, &file.raw);
        let path = top.join(os_name(&file.raw));
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            put(&mut hash, b"gone");
            continue;
        };
        if meta.is_symlink() {
            // git commits where it points to, not what is there.
            let target = std::fs::read_link(&path).unwrap_or_default();
            put(&mut hash, b"link");
            put(&mut hash, target.as_os_str().as_encoded_bytes());
            continue;
        }
        if meta.is_dir() {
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
        if file.untracked {
            new_lines += seen.as_ref().map_or(0, |seen| seen.lines);
        }
        file.concern =
            if named_like_a_secret(&file.name) || seen.is_some_and(|seen| seen.private_key) {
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
    private_key: bool,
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
        private_key: starts_a_private_key(start),
    })
}

fn starts_a_private_key(start: &[u8]) -> bool {
    let start = String::from_utf8_lossy(start);
    let first = start.trim_start().lines().next().unwrap_or_default();
    (first.starts_with("-----BEGIN ") && first.contains("PRIVATE KEY"))
        || first.starts_with("PuTTY-User-Key-File")
}

/// By its name alone. A template that shows which settings there are is none.
fn named_like_a_secret(name: &str) -> bool {
    let name = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    let last = name.rsplit('.').next().unwrap_or_default();
    if ["example", "sample", "template", "tmpl", "dist", "pub"].contains(&last) {
        return false;
    }
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || [
            "id_rsa",
            "id_dsa",
            "id_ecdsa",
            "id_ed25519",
            ".netrc",
            "_netrc",
            ".pgpass",
            ".pypirc",
            ".htpasswd",
            ".git-credentials",
            "credentials",
            "credentials.json",
            "credentials.yml",
            "credentials.yaml",
        ]
        .contains(&name.as_str())
        || (name.contains('.')
            && [
                "pem", "key", "p12", "pfx", "p8", "ppk", "jks", "keystore", "kdbx",
            ]
            .contains(&last))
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

async fn tracked_lines(checkout: &Checkout) -> Result<(u64, u64), String> {
    let since = match checkout.commit("HEAD").await? {
        Some(head) => head,
        None => checkout.empty_tree().await?,
    };
    let counts = checkout
        .git
        .read(look(&[
            "diff",
            "--numstat",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=dirty",
            &since,
            "--",
        ]))
        .await?;
    let (mut added, mut removed) = (0, 0);
    for entry in counts.text().split('\0') {
        let mut fields = entry.splitn(3, '\t');
        // A binary file has `-` for both.
        let mut next = || {
            fields
                .next()
                .and_then(|field| field.trim().parse::<u64>().ok())
                .unwrap_or(0)
        };
        added += next();
        removed += next();
    }
    Ok((added, removed))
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
    fn a_secret_is_known_by_its_name() {
        for name in [
            ".env",
            "app/.env.production",
            "prod.env",
            "keys/id_ed25519",
            "tls/server.KEY",
            "store.p12",
            ".git-credentials",
            "credentials.json",
        ] {
            assert!(named_like_a_secret(name), "{name}");
        }
        for name in [
            ".env.example",
            ".env.production.sample",
            "id_ed25519.pub",
            "src/environment.rs",
            "docs/credentials.md",
            "key",
            "src/key.rs",
        ] {
            assert!(!named_like_a_secret(name), "{name}");
        }
    }

    #[test]
    fn a_private_key_is_known_by_its_first_line() {
        let key = |kind: &str| format!("\n-----BEGIN {kind}-----\nabc\n");
        for kind in ["PRIVATE KEY", "RSA PRIVATE KEY", "OPENSSH PRIVATE KEY"] {
            assert!(starts_a_private_key(key(kind).as_bytes()), "{kind}");
        }
        assert!(!starts_a_private_key(key("CERTIFICATE").as_bytes()));
        let told = format!("How a key looks:{}", key("PRIVATE KEY"));
        assert!(!starts_a_private_key(told.as_bytes()));
        assert!(!starts_a_private_key(b"\xff\xfe\0"));
    }

    #[test]
    fn a_status_is_read_by_its_fields() {
        let status = b"1 .M N... 100644 100644 100644 aa bb a b.txt\0\
            1 AD N... 000000 100644 000000 aa bb never\0\
            u UU N... 100644 100644 100644 100644 aa bb cc both\0\
            ? -lead\0? new\nline\0? other/checkout/\0";
        let (files, conflicts) = listed(status);
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["-lead", "a b.txt", "both", "new\nline"]);
        assert!(conflicts);
        assert_eq!(files.iter().filter(|file| file.untracked).count(), 2);
    }

    #[test]
    fn a_sentence_names_a_few() {
        let names: Vec<String> = (1..=7).map(|n| n.to_string()).collect();
        assert_eq!(some(&names[..2]), "1, 2");
        assert_eq!(some(&names), "1, 2, 3, 4, 5 and 2 more");
    }
}
