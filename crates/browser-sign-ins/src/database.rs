// Ported from T3 Code. Copyright (c) 2026 T3 Tools Inc. MIT License, see NOTICE.

//! Rows are never read from a browser's own database: it is copied to a private
//! folder, the copy is read, and the folder is removed.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, OpenFlags, Row};

use crate::{ReadError, Secret, cookie};

const PREFIX: &str = "iii-sign-ins-";

/// Copies the database at `source`, lets `read` have the copy and removes it.
///
/// `VACUUM INTO` takes in what is still in the write-ahead log. Both files are
/// opened read only. The folder is gone when this returns, also after an error
/// or a panic; Ctrl-C has no effect in between (`Uninterrupted`).
pub(crate) fn with_copy<T>(
    temp: &Path,
    source: &Path,
    read: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Result<T, ReadError> {
    // Dropped last, after the folder.
    let _uninterrupted = Uninterrupted::begin();
    let mut folder = tempfile::Builder::new();
    folder.prefix(PREFIX);
    // Without this the folder follows the umask, and others could read it.
    #[cfg(unix)]
    folder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    let folder = folder
        .tempdir_in(temp)
        .map_err(|_| ReadError::NoTemporaryFolder)?;

    let result = copy_and_read(source, &folder.path().join("copy.sqlite"), read);

    let path = folder.path().to_path_buf();
    folder.close().map_err(|_| ReadError::CopyLeft(path))?;
    result
}

fn copy_and_read<T>(
    source: &Path,
    copy: &Path,
    read: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Result<T, ReadError> {
    let target = copy.to_str().ok_or(ReadError::NoTemporaryFolder)?;
    open(source)
        .and_then(|original| original.execute("vacuum into ?1", [target]))
        .map_err(|error| failure(&error))?;
    open(copy)
        .and_then(|copy| read(&copy))
        .map_err(|error| failure(&error))
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(Duration::from_millis(500))?;
    // What SQLite sets aside while it works stays off the disk.
    connection.execute_batch("pragma temp_store = memory")?;
    Ok(connection)
}

/// A name or a value from a row, `None` when it isn't text: one such cookie
/// must not keep the others from being read.
pub(crate) fn secret(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Secret>> {
    Ok(row.get_ref(column)?.as_bytes().ok().and_then(cookie::text))
}

/// Only the kind: SQLite's own text could quote what it read.
fn failure(error: &rusqlite::Error) -> ReadError {
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => ReadError::InUse,
        _ => ReadError::Unreadable,
    }
}

/// Removes copies a killed run left behind. Only folders with this program's
/// name that are older than ten minutes: another run may be at work.
pub fn remove_leftovers(temp: &Path) {
    let Ok(entries) = std::fs::read_dir(temp) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(PREFIX));
        // The entry's own type and age: a link is not followed.
        let old = entry.metadata().is_ok_and(|metadata| {
            metadata.is_dir()
                && metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(600))
        });
        if ours && old {
            // Someone else's in a shared folder stays, as it should.
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// While one of these lives, Ctrl-C, a closed terminal and a polite kill are
/// ignored, so a copy is never left on the disk. It lives as long as copying
/// and reading takes, never while a person is asked something.
///
/// On Windows it does nothing: there a Ctrl-C at that moment leaves the copy to
/// [`remove_leftovers`], as `kill -9` does everywhere.
struct Uninterrupted;

#[cfg(unix)]
mod signals {
    use std::sync::{Mutex, PoisonError};

    const HELD: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

    /// How many copies there are, and what the signals did before the first.
    static BEFORE: Mutex<(usize, [libc::sighandler_t; 3])> = Mutex::new((0, [libc::SIG_DFL; 3]));

    pub(super) fn hold() {
        let mut before = BEFORE.lock().unwrap_or_else(PoisonError::into_inner);
        if before.0 == 0 {
            for (signal, previous) in HELD.into_iter().zip(&mut before.1) {
                // SAFETY: ignoring a signal installs no handler of ours.
                let was = unsafe { libc::signal(signal, libc::SIG_IGN) };
                *previous = if was == libc::SIG_ERR {
                    libc::SIG_DFL
                } else {
                    was
                };
            }
        }
        before.0 += 1;
    }

    pub(super) fn release() {
        let mut before = BEFORE.lock().unwrap_or_else(PoisonError::into_inner);
        before.0 -= 1;
        if before.0 == 0 {
            for (signal, previous) in HELD.into_iter().zip(before.1) {
                // SAFETY: `previous` is what `signal` returned for this signal.
                unsafe { libc::signal(signal, previous) };
            }
        }
    }
}

impl Uninterrupted {
    fn begin() -> Self {
        #[cfg(unix)]
        signals::hold();
        Self
    }
}

impl Drop for Uninterrupted {
    fn drop(&mut self) {
        #[cfg(unix)]
        signals::release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(folder: &Path) -> usize {
        std::fs::read_dir(folder).unwrap().count()
    }

    fn made_up_database(folder: &Path) -> std::path::PathBuf {
        let path = folder.join("made-up.sqlite");
        let database = Connection::open(&path).unwrap();
        database
            .execute_batch("create table t (v); insert into t values (1);")
            .unwrap();
        path
    }

    #[test]
    fn the_copy_has_what_is_still_in_the_log_and_is_removed() {
        let folder = tempfile::tempdir().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let source = folder.path().join("made-up.sqlite");
        let writer = Connection::open(&source).unwrap();
        writer
            .execute_batch(
                "pragma journal_mode = wal; pragma wal_autocheckpoint = 0; \
                 create table t (v); insert into t values (1), (2);",
            )
            .unwrap();

        let count: i64 = with_copy(temp.path(), &source, |copy| {
            assert_eq!(entries(temp.path()), 1);
            copy.query_row("select count(*) from t", [], |row| row.get(0))
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(entries(temp.path()), 0);
    }

    #[test]
    fn the_copy_is_removed_after_an_error_and_after_a_panic() {
        let folder = tempfile::tempdir().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let source = made_up_database(folder.path());

        let error = with_copy(temp.path(), &source, |copy| {
            copy.query_row("select v from missing", [], |row| row.get::<_, i64>(0))
        });
        assert!(matches!(error, Err(ReadError::Unreadable)));
        assert_eq!(entries(temp.path()), 0);

        let panicked = std::panic::catch_unwind(|| {
            with_copy(temp.path(), &source, |_| -> rusqlite::Result<()> {
                panic!("made up")
            })
        });
        assert!(panicked.is_err());
        assert_eq!(entries(temp.path()), 0);
    }

    #[test]
    fn neither_file_can_be_written() {
        let folder = tempfile::tempdir().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let source = made_up_database(folder.path());
        assert!(
            open(&source)
                .unwrap()
                .execute("insert into t values (2)", [])
                .is_err()
        );
        let written = with_copy(temp.path(), &source, |copy| {
            copy.execute("insert into t values (2)", [])
        });
        assert!(written.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_can_open_the_folder() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let source = made_up_database(folder.path());
        with_copy(temp.path(), &source, |_| {
            let copy = std::fs::read_dir(temp.path())
                .unwrap()
                .next()
                .unwrap()
                .unwrap();
            assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o700);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn leftovers_go_only_when_they_are_old_and_ours() {
        let temp = tempfile::tempdir().unwrap();
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        for (name, old) in [
            ("iii-sign-ins-old", true),
            ("iii-sign-ins-new", false),
            ("someone-elses", true),
        ] {
            let path = temp.path().join(name);
            std::fs::create_dir(&path).unwrap();
            if old {
                std::fs::File::open(&path)
                    .unwrap()
                    .set_modified(long_ago)
                    .unwrap();
            }
        }
        remove_leftovers(temp.path());
        assert!(!temp.path().join("iii-sign-ins-old").exists());
        assert!(temp.path().join("iii-sign-ins-new").exists());
        assert!(temp.path().join("someone-elses").exists());
    }
}
