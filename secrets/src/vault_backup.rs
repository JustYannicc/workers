//! Keep the exact previous file before upgrading the index. The source
//! timestamp and digest make a retry after a crash reuse the same copy.
use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use crate::error::SecretsError;
use crate::fsutil;
use crate::vault::Vault;

fn keep(path: &Path, version: u32, bytes: &[u8]) -> io::Result<String> {
    let source = fs::symlink_metadata(path)?;
    if !source.is_file() {
        return Err(io::Error::other("index is not a regular file"));
    }
    let stamp = source
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_micros();
    let digest = Sha256::digest(bytes);
    let name = format!("vault.v{version}.{stamp}.{digest:x}.json");
    let copy = path.with_file_name(&name);
    fsutil::create_private_exclusive(&copy, bytes)?;
    let metadata = fs::symlink_metadata(&copy)?;
    if !metadata.is_file() {
        return Err(io::Error::other("backup is not a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o7777 != fsutil::FILE_MODE {
            return Err(io::Error::other("backup permissions are not 0600"));
        }
    }
    fs::File::open(&copy)?.sync_all()?;
    #[cfg(unix)]
    fsutil::sync_dir(
        path.parent()
            .ok_or_else(|| io::Error::other("no parent directory"))?,
    )?;
    if fs::read(&copy)? != bytes || fs::read(path)? != bytes {
        return Err(io::Error::other("backup does not match the index"));
    }
    Ok(name)
}

pub(crate) fn before_upgrade(path: &Path, expected: &Vault) -> Result<String, SecretsError> {
    let failed = || SecretsError::vault("could not verify the pre-migration index backup");
    let bytes = fs::read(path).map_err(|_| failed())?;
    let original: Vault = serde_json::from_slice(&bytes).map_err(|_| failed())?;
    if &original != expected {
        return Err(failed());
    }
    keep(path, expected.version, &bytes).map_err(|error| {
        if fsutil::link_failed(&error) {
            SecretsError::vault(fsutil::HARD_LINK_REQUIRED)
        } else {
            failed()
        }
    })
}
