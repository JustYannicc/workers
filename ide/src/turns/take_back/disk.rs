//! A file as it is on disk, and the two ways it changes here. Both compare right
//! before they do it, so that nothing a person saved meanwhile is lost.

use std::path::Path;

use crate::code::functions::create_file::content_revision;

/// What a path is at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Missing,
    /// A file with the content of this revision, or a link that leads to it.
    Holds(String),
    Unknown,
}

const LINK: u32 = 0o120000;

/// What a file is besides its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// As git keeps it: whether it is a link, else only whether it runs.
    Git(u32),
    /// As it was on disk.
    Disk(u32),
}

impl Mode {
    pub fn git(octal: &str) -> Option<Self> {
        u32::from_str_radix(octal, 8).ok().map(Self::Git)
    }

    fn is_link(self) -> bool {
        let (Self::Git(mode) | Self::Disk(mode)) = self;
        mode & 0o170000 == LINK
    }
}

pub enum Refused {
    /// It isn't what it should be any more.
    Changed,
    Failed(String),
}

/// `path` with its content. A folder and what can't be read are unknown.
pub async fn read(path: &str) -> (State, Vec<u8>) {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    let meta = match tokio::fs::symlink_metadata(path).await {
        Ok(meta) => meta,
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) => return (State::Missing, vec![]),
        Err(_) => return (State::Unknown, vec![]),
    };
    let body = if meta.is_symlink() {
        let target = tokio::fs::read_link(path).await;
        target.map(|to| to.to_string_lossy().into_owned().into_bytes())
    } else if meta.is_file() {
        tokio::fs::read(path).await
    } else {
        return (State::Unknown, vec![]);
    };
    match body {
        Ok(body) => (State::Holds(content_revision(&body)), body),
        Err(_) => (State::Unknown, vec![]),
    }
}

pub async fn is_folder(path: &str) -> bool {
    let meta = tokio::fs::symlink_metadata(path).await;
    meta.is_ok_and(|meta| meta.is_dir())
}

/// Its `st_mode`; none where there are none.
#[cfg_attr(not(unix), allow(unused_variables))]
pub async fn mode_of(path: &str) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = tokio::fs::symlink_metadata(path).await;
        meta.ok().map(|meta| meta.mode())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// `body` at `path`, all at once: a link where it was one, a script that runs where it
/// ran, else as open as the file that is there. With `expected`, only while the path
/// is that.
pub async fn replace(
    path: &str,
    body: &[u8],
    mode: Option<Mode>,
    expected: Option<&State>,
) -> Result<(), Refused> {
    let failed = |what: &str, e: std::io::Error| Refused::Failed(format!("{what} failed: {e}"));
    if let Some(parent) = Path::new(path).parent() {
        let made = tokio::fs::create_dir_all(parent).await;
        made.map_err(|e| failed("create parent", e))?;
    }
    let tmp = format!("{path}.iii-revert.tmp");
    let _ = tokio::fs::remove_file(&tmp).await;
    let written = write(&tmp, body, mode, mode_of(path).await).await;
    let outcome = match written {
        Err(e) => Err(failed("write", e)),
        Ok(()) if !is(path, expected).await => Err(Refused::Changed),
        Ok(()) => {
            let renamed = tokio::fs::rename(&tmp, path).await;
            renamed.map_err(|e| failed("replace", e))
        }
    };
    if outcome.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    outcome
}

/// The file at `path` goes, while it is `expected`.
pub async fn remove(path: &str, expected: &State) -> Result<(), Refused> {
    if !is(path, Some(expected)).await {
        return Err(Refused::Changed);
    }
    let removed = tokio::fs::remove_file(path).await;
    removed.map_err(|e| Refused::Failed(format!("remove failed: {e}")))
}

async fn is(path: &str, expected: Option<&State>) -> bool {
    match expected {
        Some(expected) => read(path).await.0 == *expected,
        None => true,
    }
}

#[cfg(unix)]
async fn write(
    tmp: &str,
    body: &[u8],
    mode: Option<Mode>,
    there: Option<u32>,
) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::AsyncWriteExt;
    if mode.is_some_and(Mode::is_link) {
        return tokio::fs::symlink(String::from_utf8_lossy(body).into_owned(), tmp).await;
    }
    // Nobody else reads it before it is as open as it should be.
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    let mut file = options.open(tmp).await?;
    file.write_all(body).await?;
    file.flush().await?;
    let there = there.filter(|mode| mode & 0o170000 == 0o100000);
    let there = there.unwrap_or(0o644) & 0o7777;
    let bits = match mode {
        Some(Mode::Disk(mode)) => mode & 0o7777,
        Some(Mode::Git(mode)) if mode & 0o111 != 0 => there | 0o111,
        Some(Mode::Git(_)) => there & !0o111,
        None => there,
    };
    tokio::fs::set_permissions(tmp, std::fs::Permissions::from_mode(bits)).await
}

#[cfg(not(unix))]
async fn write(
    tmp: &str,
    body: &[u8],
    _mode: Option<Mode>,
    _there: Option<u32>,
) -> std::io::Result<()> {
    tokio::fs::write(tmp, body).await
}
