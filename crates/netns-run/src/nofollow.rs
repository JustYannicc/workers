//! Opens a mask's target without following a symlink anywhere along its path, so what is mounted
//! over is the path the spec names, even if a process of the same user swapped a component for a
//! link since the path was checked.
//!
//! `openat2(2)` with `RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS` where the kernel has it (5.6);
//! elsewhere a walk from `/`, one component at a time, each opened `O_PATH | O_NOFOLLOW` and
//! refused when it is a link. The mount then goes onto `/proc/self/fd/<n>`, which names the
//! opened object itself.

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path};

fn last_error() -> std::io::Error {
    std::io::Error::last_os_error()
}

fn symlink_in(path: &Path) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        format!(
            "{} has a symlink along its path; a mask is mounted only on the path it names",
            path.display()
        ),
    )
}

/// `path`, which must be absolute, opened `O_PATH` without following any symlink on the way.
/// A symlink anywhere along it is `InvalidInput`.
pub fn open(path: &Path) -> std::io::Result<OwnedFd> {
    if !path.is_absolute() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not an absolute path", path.display()),
        ));
    }
    match open2(path) {
        Err(error) if matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EPERM)) => {
            walk(path)
        }
        Err(error) if error.raw_os_error() == Some(libc::ELOOP) => Err(symlink_in(path)),
        other => other,
    }
}

/// `openat2(2)` from `/`.
fn open2(path: &Path) -> std::io::Result<OwnedFd> {
    let name = CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    // SAFETY: `open_how` is plain data; every field the kernel reads is set.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = (libc::O_PATH | libc::O_CLOEXEC) as u64;
    how.resolve = libc::RESOLVE_NO_SYMLINKS | libc::RESOLVE_NO_MAGICLINKS;
    // SAFETY: openat2(2) with a NUL-terminated path and a struct that outlive the call; the
    // descriptor it returns is owned from here on.
    unsafe {
        let fd = libc::syscall(
            libc::SYS_openat2,
            libc::AT_FDCWD,
            name.as_ptr(),
            &raw const how,
            size_of::<libc::open_how>(),
        );
        if fd < 0 {
            return Err(last_error());
        }
        Ok(OwnedFd::from_raw_fd(fd as libc::c_int))
    }
}

/// One component at a time from `/`, none of them a link.
fn walk(path: &Path) -> std::io::Result<OwnedFd> {
    let open_at = |dir: libc::c_int, name: &[u8]| -> std::io::Result<OwnedFd> {
        let name = CString::new(name).map_err(std::io::Error::other)?;
        // SAFETY: openat(2) and fstat(2) on descriptors this owns, into a zeroed struct; the
        // descriptor is owned from here on.
        unsafe {
            let fd = libc::openat(
                dir,
                name.as_ptr(),
                libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            );
            if fd < 0 {
                return Err(last_error());
            }
            let fd = OwnedFd::from_raw_fd(fd);
            let mut stat: libc::stat = std::mem::zeroed();
            if libc::fstat(fd.as_raw_fd(), &raw mut stat) != 0 {
                return Err(last_error());
            }
            if stat.st_mode & libc::S_IFMT == libc::S_IFLNK {
                return Err(symlink_in(path));
            }
            Ok(fd)
        }
    };
    let mut at = open_at(libc::AT_FDCWD, b"/")?;
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(name) => at = open_at(at.as_raw_fd(), name.as_bytes())?,
            // `..` could climb out through a component already opened; `.` changes nothing.
            Component::CurDir | Component::ParentDir | Component::Prefix(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("{} is not a plain absolute path", path.display()),
                ));
            }
        }
    }
    Ok(at)
}

/// The path that names `fd` for `mount(2)`.
pub fn proc_path(fd: &OwnedFd) -> CString {
    CString::new(format!("/proc/self/fd/{}", fd.as_raw_fd())).expect("no NUL in a number")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn identity(fd: &OwnedFd) -> (u64, u64) {
        let meta = std::fs::metadata(format!("/proc/self/fd/{}", fd.as_raw_fd())).unwrap();
        (meta.dev(), meta.ino())
    }

    #[test]
    fn a_path_with_a_symlink_anywhere_along_it_is_refused_both_ways() {
        let dir = std::env::temp_dir().join(format!("netns-run-nofollow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("real/inner")).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let real = dir.join("real/inner");
        let through = dir.join("link/inner");
        let last = dir.join("link");

        let opened = open(&real).unwrap();
        let meta = std::fs::metadata(&real).unwrap();
        assert_eq!(identity(&opened), (meta.dev(), meta.ino()));
        assert_eq!(identity(&walk(&real).unwrap()), (meta.dev(), meta.ino()));
        for path in [&through, &last] {
            for (how, result) in [("openat2", open(path)), ("walk", walk(path))] {
                let error = result.unwrap_err();
                assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::InvalidInput,
                    "{how}: {error}"
                );
                assert!(error.to_string().contains("symlink"), "{how}: {error}");
            }
        }
        assert!(open(Path::new("relative/path")).is_err());
        assert!(walk(&dir.join("real/../real")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
