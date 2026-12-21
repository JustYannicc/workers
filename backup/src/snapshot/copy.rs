//! Copy the files of a running project: databases in one transaction, stored
//! objects with their data, and only links that a restore can follow.
use crate::{Host, ensure_running};
use anyhow::{Result, anyhow, ensure};
use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
};
use std::{
    fs,
    io::{ErrorKind, Read},
    os::unix::fs::{FileTypeExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use walkdir::WalkDir;

fn database(from: &Path, to: &Path) -> Result<()> {
    let db = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // One read transaction for the whole copy. Without it SQLite starts over
    // whenever another process writes, and a busy database never finishes.
    db.execute_batch("BEGIN")?;
    db.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    })?;
    let mut dest = Connection::open(to)?;
    let mut progress = Instant::now();
    let backup = Backup::new(&db, &mut dest)?;
    loop {
        ensure_running()?;
        ensure!(
            progress.elapsed() < Duration::from_secs(300),
            "online SQLite backup timed out"
        );
        match backup.step(256)? {
            StepResult::Done => break,
            StepResult::More => progress = Instant::now(),
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    drop(backup);
    dest.execute_batch("PRAGMA journal_mode=DELETE;")?;
    Ok(())
}

/// Where the `storage` worker keeps local buckets, below `data`.
pub(super) const OBJECTS: &str = "storage/buckets";

pub(super) fn is_sqlite(path: &Path) -> Result<bool> {
    let mut header = [0; 16];
    let n = fs::File::open(path)?.read(&mut header)?;
    Ok(n == 16 && &header == b"SQLite format 3\0")
}

fn skip(relative: &Path, live: Option<&Host>) -> bool {
    if let Some(host) = live {
        if relative.starts_with("queue") || relative.starts_with("state") {
            return true;
        }
        if let Ok(bucket) = relative.strip_prefix(OBJECTS) {
            return host
                .omit_buckets
                .iter()
                .any(|name| bucket.starts_with(name));
        }
        // Kept objects are opaque. Even a file named *.tmp or *.key is user data.
        if relative.starts_with("storage") {
            return false;
        }
    }
    let name = relative.file_name().unwrap_or_default().to_string_lossy();
    name.ends_with("-token") || name.ends_with(".key") || name.ends_with(".tmp")
}

/// Links Chromium keeps in a profile while it runs, and leaves there when it
/// is killed. They name its process and hold no data.
const CHROMIUM_LINKS: [&str; 4] = [
    "SingletonLock",
    "SingletonCookie",
    "SingletonSocket",
    "RunningChromeVersion",
];

/// Chromium locks the databases of a profile in use, so nothing can read a
/// consistent copy. A killed one leaves this link and perhaps half a write,
/// which only the next start can repair, so its profile counts as locked too.
fn profile_locked(dir: &Path) -> bool {
    dir.join("SingletonLock").symlink_metadata().is_ok()
}

/// Every link must lead to something in the same copy. Any other would leave
/// the snapshot without its target, or point a restore at the live project.
pub(super) fn check_links(root: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    for entry in WalkDir::new(&root) {
        let entry = entry?;
        if entry.file_type().is_symlink() {
            let inside = !fs::read_link(entry.path())?.is_absolute()
                && entry
                    .path()
                    .canonicalize()
                    .is_ok_and(|target| target.starts_with(&root));
            ensure!(inside, "link to something outside the snapshot");
        }
    }
    Ok(())
}

fn copy_file(from: &Path, to: &Path, opaque: bool) -> Result<()> {
    if !opaque && is_sqlite(from)? {
        database(from, to)?;
        fs::set_permissions(to, from.metadata()?.permissions())?;
        return Ok(());
    }
    // SQLite leaves an empty file when a database is opened and never written.
    ensure!(
        opaque
            || !matches!(
                from.extension().and_then(|s| s.to_str()),
                Some("sqlite" | "sqlite3" | "db")
            )
            || from.metadata()?.len() == 0,
        "invalid SQLite header"
    );
    fs::copy(from, to)?;
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    // The owner must be able to fill this copy, and to delete it.
    let mode = from.metadata()?.permissions().mode() | 0o700;
    fs::set_permissions(to, fs::Permissions::from_mode(mode))?;
    Ok(())
}

fn gone(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|e| e.kind() == ErrorKind::NotFound)
}

/// How to read one source.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    /// Leave out what only a graceful stop can capture.
    pub(super) live: Option<&'a Host>,
    /// Writers are running, so a file may go between listing and copying.
    pub(super) moving: bool,
}

/// Returns the browser profiles left out because they were locked.
pub(super) fn copy_tree(from: &Path, to: &Path, source: Source) -> Result<Vec<String>> {
    let mut left_out = Vec::new();
    // A link without a target is not an absent source: it fails below.
    if gone(from) {
        return Ok(left_out);
    }
    ensure!(
        !to.starts_with(from.canonicalize()?),
        "backup directory inside source"
    );
    ensure!(
        !skip(Path::new(from.file_name().unwrap_or_default()), None),
        "excluded source"
    );
    for entry in WalkDir::new(from)
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|e| {
            let relative = e.path().strip_prefix(from).unwrap();
            if skip(relative, source.live) {
                return false;
            }
            let locked = source.live.is_some()
                && !relative.starts_with("storage")
                && e.file_type().is_dir()
                && profile_locked(e.path());
            if locked {
                left_out.push(relative.to_string_lossy().into_owned());
            }
            !locked
        })
    {
        ensure_running()?;
        let entry = match entry {
            Err(e)
                if source.moving
                    && e.io_error()
                        .is_some_and(|e| e.kind() == ErrorKind::NotFound) =>
            {
                continue;
            }
            entry => entry?,
        };
        let path = entry.path();
        let relative = path.strip_prefix(from)?;
        let kind = entry.file_type();
        let dest = if relative.as_os_str().is_empty() {
            ensure!(!kind.is_symlink(), "source is a link");
            to.to_owned()
        } else {
            to.join(relative)
        };
        let left_by_chromium =
            kind.is_symlink() && CHROMIUM_LINKS.iter().any(|name| entry.file_name() == *name);
        if kind.is_socket() || kind.is_fifo() || left_by_chromium {
            continue;
        }
        ensure!(
            kind.is_dir() || kind.is_file() || kind.is_symlink(),
            "unsupported source entry"
        );
        // Stored objects are user data, whatever they are called or hold.
        let opaque = source.live.is_some() && relative.starts_with("storage");
        if !opaque && kind.is_file() {
            // The copy of a database already holds what these files add to it.
            let name = entry.file_name().to_string_lossy();
            if ["-wal", "-shm", "-journal"].iter().any(|suffix| {
                name.strip_suffix(suffix)
                    .is_some_and(|base| is_sqlite(&path.with_file_name(base)).unwrap_or(false))
            }) {
                continue;
            }
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        let copied = if kind.is_dir() {
            copy_dir(path, &dest)
        } else if kind.is_symlink() {
            fs::read_link(path)
                .and_then(|target| symlink(target, &dest))
                .map_err(Into::into)
        } else {
            copy_file(path, &dest, opaque)
        };
        if let Err(error) = copied {
            // It may be back already, so the error counts too.
            let missing = error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == ErrorKind::NotFound);
            if !(source.moving && (missing || gone(path))) {
                return Err(error);
            }
            if kind.is_dir() {
                // Nothing below it was copied: the walk finds it gone as well.
                let _ = fs::remove_dir(&dest);
            } else if !gone(&dest) {
                fs::remove_file(&dest)?;
            }
        }
    }
    Ok(left_out)
}

/// The `storage` worker keeps an object as a JSON file that names its data file
/// beside it.
fn object_data(json: &[u8]) -> Option<String> {
    let object: serde_json::Value = serde_json::from_slice(json).ok()?;
    let name = object["data_file"].as_str()?;
    (Path::new(name).file_name() == Some(name.as_ref())).then(|| name.to_owned())
}

/// The objects below `root` whose data file is not there.
pub(super) fn broken_objects(root: &Path) -> Result<Vec<PathBuf>> {
    let mut broken = Vec::new();
    if gone(root) {
        return Ok(broken);
    }
    for entry in WalkDir::new(root) {
        ensure_running()?;
        let entry = entry?;
        let path = entry.path();
        if entry.file_type().is_file()
            && path.extension().is_some_and(|e| e == "json")
            && let Some(data) = object_data(&fs::read(path)?)
            && !path.with_file_name(data).is_file()
        {
            broken.push(path.to_owned());
        }
    }
    Ok(broken)
}

/// An object replaced during the copy can lack its data. A replacement gets a
/// new data file, which never changes, so reading the JSON first and then the
/// file it names gives a pair that fits.
pub(super) fn repair_objects(from: &Path, to: &Path) -> Result<()> {
    for copy in broken_objects(to)? {
        let source = from.join(copy.strip_prefix(to)?);
        let mut tries = 0;
        loop {
            ensure_running()?;
            ensure!(tries < 100, "stored object without data");
            tries += 1;
            let json = match fs::read(&source) {
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    fs::remove_file(&copy)?;
                    break;
                }
                json => json?,
            };
            let data = object_data(&json).ok_or_else(|| anyhow!("invalid stored object"))?;
            match fs::copy(source.with_file_name(&data), copy.with_file_name(&data)) {
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                copied => {
                    copied?;
                    fs::write(&copy, json)?;
                    break;
                }
            }
        }
    }
    Ok(())
}
