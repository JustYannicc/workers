//! A file for a moment, in the checkout's git folder: a confined call may write
//! there, and nobody commits it.

use std::path::{Path, PathBuf};

pub(super) struct Scratch(PathBuf);

impl Scratch {
    pub fn new(git_dir: &Path, what: &str) -> Self {
        let name = format!("iii-publish-{}.{what}", uuid::Uuid::new_v4().simple());
        Self(git_dir.join(name))
    }

    /// One that only this user can read.
    pub fn private(git_dir: &Path, what: &str) -> std::io::Result<Self> {
        let scratch = Self::new(git_dir, what);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&scratch.0)?;
        Ok(scratch)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
