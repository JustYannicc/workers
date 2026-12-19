//! What the launcher checks of the assignments file and the routes' state folder before it trusts
//! them: that the file is a regular file of the launcher's own uid, readable by it alone, and not
//! a symlink, and that the state folder it masks is the one the tailscale worker wrote the file
//! for (by device and inode).
//!
//! These catch accidents and stale state: a file left by another user or copied in by hand, a
//! state folder moved or made again since the file was written. They are no defence against a
//! process of the same uid, which can write the file and the folder as the tailscale worker does;
//! the README says why that is not a boundary here.

use std::path::Path;

use crate::egress::assignments::file::{self, AssignmentsFile, FileId};

/// Reads the assignments file at `path` as [`file::read`] does, refusing one that is a symlink,
/// is not a regular file, is not owned by this process's uid, or has a mode other than `0600`.
/// `Ok(None)` when there is none. The checks are made on the file that is read (opened without
/// following a link, then examined), not on its path.
pub fn read(path: &Path) -> Result<Option<AssignmentsFile>, String> {
    #[cfg(unix)]
    {
        use std::io::Read;
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path);
        let mut opened = match opened {
            Ok(opened) => opened,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) if error.raw_os_error() == Some(libc::ELOOP) => {
                return Err(format!(
                    "{} is a symlink; the launcher reads the assignments file only where the tailscale worker writes it",
                    path.display()
                ));
            }
            Err(error) => return Err(format!("{} cannot be read: {error}", path.display())),
        };
        let meta = opened
            .metadata()
            .map_err(|error| format!("{} cannot be read: {error}", path.display()))?;
        if !meta.file_type().is_file() {
            return Err(format!("{} is not a regular file", path.display()));
        }
        // SAFETY: geteuid(2) cannot fail.
        let own = unsafe { libc::geteuid() };
        if meta.uid() != own {
            return Err(format!(
                "{} is owned by uid {}, not this launcher's uid {own}; the tailscale worker writes it as the launcher's own user",
                path.display(),
                meta.uid()
            ));
        }
        if meta.mode() & 0o7777 != 0o600 {
            return Err(format!(
                "{} has mode {:04o}, not 0600; the tailscale worker writes it readable by its user alone",
                path.display(),
                meta.mode() & 0o7777
            ));
        }
        let mut text = String::new();
        opened
            .read_to_string(&mut text)
            .map_err(|error| format!("{} cannot be read: {error}", path.display()))?;
        file::parse(path, &text).map(Some)
    }
    #[cfg(not(unix))]
    {
        file::read(path)
    }
}

/// The device and inode of the folder at `path`, opened without following a final symlink.
pub fn identity_of(path: &Path) -> std::io::Result<FileId> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(path)?;
        let meta = opened.metadata()?;
        Ok(FileId {
            dev: meta.dev(),
            ino: meta.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Refuses unless the routes' state folder the file names is the one the tailscale worker
/// recorded when it wrote the file: same device and inode, opened as a folder, not a symlink.
pub fn state_root(file: &AssignmentsFile) -> Result<(), String> {
    let root = &file.state_root;
    let Some(recorded) = file.state_root_id else {
        return Err(format!(
            "the assignments file does not record which folder {} is (written by an older tailscale worker); start the tailscale worker so it writes the file again",
            root.display()
        ));
    };
    let opened = identity_of(root)
        .map_err(|error| format!("the routes' state folder {}: {error}", root.display()))?;
    if opened != recorded {
        return Err(format!(
            "the routes' state folder {} is not the one the assignments file was written for (device {} inode {}, recorded {} {}): it was moved or made again since",
            root.display(),
            opened.dev,
            opened.ino,
            recorded.dev,
            recorded.ino
        ));
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ts-checks-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn written(path: &Path, state_root: &Path, id: Option<FileId>) {
        let file = AssignmentsFile {
            state_root: state_root.to_path_buf(),
            state_root_id: id,
            ..AssignmentsFile::default()
        };
        file::write(path, &file).unwrap();
    }

    #[test]
    fn a_file_that_is_a_symlink_not_0600_or_not_a_file_is_refused() {
        let dir = dir("file");
        let path = dir.join("egress-assignments.json");
        assert_eq!(read(&path), Ok(None));
        written(&path, &dir, None);
        assert!(read(&path).unwrap().is_some());

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let refused = read(&path).unwrap_err();
        assert!(refused.contains("mode 0644, not 0600"), "{refused}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

        let link = dir.join("link.json");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read(&link).unwrap_err().contains("is a symlink"));

        let folder = dir.join("folder.json");
        std::fs::create_dir(&folder).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read(&folder).unwrap_err().contains("not a regular file"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_state_root_made_again_or_unrecorded_is_refused() {
        let dir = dir("root");
        let root = dir.join("routes");
        std::fs::create_dir(&root).unwrap();
        let path = dir.join("egress-assignments.json");
        written(&path, &root, Some(identity_of(&root).unwrap()));
        let file = read(&path).unwrap().unwrap();
        assert_eq!(state_root(&file), Ok(()));

        // Made again at the same path: another inode.
        let kept = dir.join("kept");
        std::fs::rename(&root, &kept).unwrap();
        std::fs::create_dir(&root).unwrap();
        let refused = state_root(&file).unwrap_err();
        assert!(refused.contains("is not the one"), "{refused}");

        // A symlink to the folder it was written for.
        std::fs::remove_dir(&root).unwrap();
        std::os::unix::fs::symlink(&kept, &root).unwrap();
        assert!(state_root(&file).is_err(), "a link is not followed");

        let unrecorded = AssignmentsFile {
            state_root_id: None,
            ..file
        };
        assert!(
            state_root(&unrecorded)
                .unwrap_err()
                .contains("older tailscale worker")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
