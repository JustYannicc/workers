//! Folders the worker makes under its data directory for one use each: upload staging and
//! incognito downloads under `tmp`, local Scrapling profiles under `scrapling-profiles`.
//!
//! They must be the same folders inside Chromium's network namespace as outside it, so they
//! cannot live in the system temporary folder, which the namespace masks. Nothing empties the
//! data directory on a crash or a reboot the way something empties `/tmp`, so the worker empties
//! these itself: at startup, before any launch, and when all browser data is cleared.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Upload staging and incognito downloads, under the data directory.
pub(crate) const SCRATCH_DIR: &str = "tmp";
/// Local Scrapling Chromium profiles, under the data directory.
pub(crate) const SCRAPLING_PROFILES_DIR: &str = "scrapling-profiles";
/// `browser::upload` staging folders, in [`SCRATCH_DIR`].
pub(crate) const UPLOAD_PREFIX: &str = "iii-browser-upload";
/// Incognito tabs' download folders, in [`SCRATCH_DIR`].
pub(crate) const INCOGNITO_DOWNLOAD_PREFIX: &str = "iii-browser-dl";
/// Local Scrapling profiles, in [`SCRAPLING_PROFILES_DIR`].
pub(crate) const SCRAPLING_PROFILE_PREFIX: &str = "browser-scrapling";

/// Worker-made folders in use right now. A sweep leaves them alone.
static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn in_use() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    IN_USE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A folder claimed before it is made and released when this is dropped, so a sweep running
/// meanwhile never removes it.
pub(crate) struct Claim(PathBuf);

impl Claim {
    pub(crate) fn new(path: PathBuf) -> Self {
        in_use().insert(path.clone());
        Self(path)
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        in_use().remove(&self.0);
    }
}

/// Remove each folder the worker made directly under `base`: a name starting with one of
/// `prefixes` and a `-`, a real folder (never a symlink) owned by this user, and neither claimed
/// nor in `keep`. Anything else there is left as it is. `base` itself must be a real folder owned
/// by this user, or nothing is touched; a missing `base` has nothing to remove. Returns how many
/// folders were removed.
pub(crate) fn sweep(base: &Path, prefixes: &[&str], keep: &[PathBuf]) -> std::io::Result<usize> {
    let metadata = match std::fs::symlink_metadata(base) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    if !metadata.is_dir() || !owned_by_this_user(&metadata) {
        return Err(std::io::Error::other(
            "the scratch folder is not a folder of this user's; nothing in it was removed",
        ));
    }
    let mut removed = 0;
    for entry in std::fs::read_dir(base)? {
        let entry = entry?;
        let made_here = entry.file_name().to_str().is_some_and(|name| {
            prefixes.iter().any(|prefix| {
                name.strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('-'))
            })
        });
        if !made_here {
            continue;
        }
        let path = entry.path();
        if keep.contains(&path) || in_use().contains(&path) {
            continue;
        }
        // `symlink_metadata` describes the entry itself: a symlink is never followed or removed.
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !metadata.is_dir() || !owned_by_this_user(&metadata) {
            continue;
        }
        // std's `remove_dir_all` removes symlinks inside without following them.
        match std::fs::remove_dir_all(&path) {
            Ok(()) => removed += 1,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(removed)
}

/// Empty both scratch folders under `data_dir` of what the worker made there, leaving `keep`.
pub(crate) fn sweep_data_dir(data_dir: &Path, keep: &[PathBuf]) -> std::io::Result<usize> {
    Ok(sweep(
        &data_dir.join(SCRATCH_DIR),
        &[UPLOAD_PREFIX, INCOGNITO_DOWNLOAD_PREFIX],
        keep,
    )? + sweep(
        &data_dir.join(SCRAPLING_PROFILES_DIR),
        &[SCRAPLING_PROFILE_PREFIX],
        keep,
    )?)
}

#[cfg(unix)]
fn owned_by_this_user(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid(2) cannot fail.
    metadata.uid() == unsafe { libc::geteuid() }
}

#[cfg(not(unix))]
fn owned_by_this_user(_metadata: &std::fs::Metadata) -> bool {
    true
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn data_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "browser-scratch-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    /// What a crashed worker leaves: one of each kind of folder, each with a file inside.
    fn leave_crash_leftovers(data: &Path) -> Vec<PathBuf> {
        let leftovers = vec![
            data.join(SCRATCH_DIR)
                .join("iii-browser-upload-41-s1-1-00ff"),
            data.join(SCRATCH_DIR).join("iii-browser-dl-41-t3-00ff"),
            data.join(SCRAPLING_PROFILES_DIR)
                .join("browser-scrapling-0123456789abcdef"),
        ];
        for leftover in &leftovers {
            std::fs::create_dir_all(leftover.join("nested")).unwrap();
            std::fs::write(leftover.join("nested/file"), b"left behind").unwrap();
        }
        leftovers
    }

    #[test]
    fn crash_leftovers_are_removed_and_nothing_else() {
        let data = data_dir();
        let leftovers = leave_crash_leftovers(&data);
        let scratch = data.join(SCRATCH_DIR);
        // Not the worker's: another name, a file with the worker's prefix, and a symlink with it
        // pointing at a folder outside, whose contents must survive.
        let foreign = scratch.join("someone-elses");
        std::fs::create_dir(&foreign).unwrap();
        let file = scratch.join("iii-browser-upload-file");
        std::fs::write(&file, b"a file, not a folder").unwrap();
        let outside = data.join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("keep"), b"keep").unwrap();
        let link = scratch.join("iii-browser-dl-link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        // One kept by the caller, one claimed by a live launch.
        let kept = scratch.join("iii-browser-dl-42-t9-00ff");
        std::fs::create_dir(&kept).unwrap();
        let claimed_path = data
            .join(SCRAPLING_PROFILES_DIR)
            .join("browser-scrapling-live");
        let claim = Claim::new(claimed_path.clone());
        std::fs::create_dir(&claimed_path).unwrap();

        assert_eq!(
            sweep_data_dir(&data, std::slice::from_ref(&kept)).unwrap(),
            3
        );
        for leftover in &leftovers {
            assert!(!leftover.exists(), "{} survived", leftover.display());
        }
        assert!(foreign.is_dir());
        assert!(file.is_file());
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(outside.join("keep").is_file());
        assert!(kept.is_dir());
        assert!(claimed_path.is_dir());

        drop(claim);
        assert_eq!(sweep_data_dir(&data, &[]).unwrap(), 2);
        assert!(!claimed_path.exists());
        assert!(!kept.exists());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn a_symlinked_scratch_folder_is_never_entered() {
        let data = data_dir();
        let elsewhere = data.join("elsewhere");
        let target = elsewhere.join("iii-browser-upload-1-s-00");
        std::fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&elsewhere, data.join(SCRATCH_DIR)).unwrap();
        assert!(sweep(&data.join(SCRATCH_DIR), &[UPLOAD_PREFIX], &[]).is_err());
        assert!(target.is_dir());
        // A missing folder has nothing to remove.
        assert_eq!(
            sweep(
                &data.join(SCRAPLING_PROFILES_DIR),
                &[SCRAPLING_PROFILE_PREFIX],
                &[]
            )
            .unwrap(),
            0
        );
        std::fs::remove_dir_all(&data).unwrap();
    }
}
