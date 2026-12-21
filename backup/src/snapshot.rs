//! The staged copy: how it is made, completed after a stop, checked and removed.
use crate::{Host, ensure_running, now, save};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags};
use std::{fs, path::Path, time::Instant};
use walkdir::WalkDir;

mod copy;
use copy::{OBJECTS, Source, broken_objects, check_links, copy_tree, is_sqlite, repair_objects};

/// How long a preparation waits for the checkpoint, in seconds.
const PREPARED: u64 = 1800;

// Called by the same executable after a graceful stop, before any writer
// restarts. A failed capture cannot publish half of a new state/queue pair.
pub fn checkpoint(host: &Host) -> Result<()> {
    let _lock = host.lock()?;
    let start = Instant::now();
    let marker = host.home.join("armed");
    if !marker.try_exists()? {
        return Ok(());
    }
    let (id, prepared): (String, u64) = serde_json::from_slice(&fs::read(&marker)?)?;
    let status = host.status()?;
    ensure!(
        id.len() == 64
            && id == status.snapshot
            && (prepared..=prepared.saturating_add(PREPARED)).contains(&now()),
        "stale backup preparation"
    );
    fs::remove_file(marker)?;
    let scratch = tempfile::tempdir_in(&host.home)?;
    for name in ["state", "queue", "secrets"] {
        copy_tree(
            &host.project.join("data").join(name),
            &scratch.path().join(name),
            Source {
                live: None,
                moving: false,
            },
        )?;
    }
    let elapsed = start.elapsed().as_millis() as u64;
    save(
        &scratch.path().join("checkpoint.json"),
        &(id, now(), elapsed),
    )?;
    let target = host.home.join("staged/project/data");
    ensure!(target.is_dir(), "missing prepared snapshot");
    for name in ["state", "queue", "secrets"] {
        if target.join(name).is_dir() {
            fs::remove_dir_all(target.join(name))?;
        }
        if scratch.path().join(name).exists() {
            fs::rename(scratch.path().join(name), target.join(name))?;
        }
    }
    fs::rename(
        scratch.path().join("checkpoint.json"),
        host.home.join("staged/checkpoint.json"),
    )?;
    Ok(())
}

/// Remove scratch copies left by a killed worker. Call with the lock held.
pub fn sweep(host: &Host) -> Result<()> {
    for entry in fs::read_dir(&host.home)? {
        let entry = entry?;
        // The prefix tempfile gives every scratch directory and unsaved file.
        if !entry.file_name().to_string_lossy().starts_with(".tmp") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// The worker deletes what is in its directory, so no source may be there.
fn separate(host: &Host) -> Result<()> {
    let home = host.home.canonicalize()?;
    for path in host.extra.values() {
        let source = path.canonicalize().unwrap_or_else(|_| path.clone());
        ensure!(
            !home.starts_with(&source)
                && !source.starts_with(&home)
                && !source.starts_with(&host.home),
            "backup directory overlaps configured source"
        );
    }
    Ok(())
}

/// Remove the staged copy of a run that ended early. It is not encrypted. One
/// that waits for a checkpoint or for `finish` stays. Call with the lock held.
pub fn discard(host: &Host) -> Result<()> {
    if host.home.join("armed").try_exists()?
        || host.home.join("staged/checkpoint.json").try_exists()?
    {
        return Ok(());
    }
    clear(host)
}

pub fn clear(host: &Host) -> Result<()> {
    separate(host)?;
    for name in ["armed", "staged/checkpoint.json"] {
        let path = host.home.join(name);
        if path.try_exists()? {
            fs::remove_file(path)?;
        }
    }
    let root = host.home.join("staged");
    if root.try_exists()? {
        fs::remove_dir_all(root)?;
    }
    Ok(())
}

/// Copy the sources. Returns the browser profiles left out because they were
/// locked, relative to `data`.
pub fn stage(host: &Host) -> Result<Vec<String>> {
    ensure!(
        !host.home.join("staged/checkpoint.json").try_exists()?,
        "unfinished checkpoint"
    );
    let marker = host.home.join("armed");
    if marker.try_exists()? {
        // No checkpoint can use it any more once its time is over, so an
        // abandoned preparation must not hold up the daily backup.
        let (_, prepared): (String, u64) = serde_json::from_slice(&fs::read(&marker)?)?;
        ensure!(
            now() > prepared.saturating_add(PREPARED),
            "waiting for a checkpoint"
        );
        clear(host)?;
    }
    separate(host)?;
    for path in host.extra.values() {
        // Configured exports are required. A disappeared mount must not
        // turn a partial snapshot into the latest verified backup.
        ensure!(path.try_exists()?, "missing configured source");
    }
    let root = host.home.canonicalize()?.join("staged");
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(root.join("project/data"))?;
    for name in [
        "worker-compose.yaml",
        "worker-compose.lock",
        "config",
        "skills",
        "agents",
    ] {
        copy_tree(
            &host.project.join(name),
            &root.join("project").join(name),
            Source {
                live: None,
                moving: true,
            },
        )?;
    }
    ensure!(
        root.join("project/worker-compose.yaml").is_file(),
        "no Compose project"
    );
    // Only a graceful stop can supply a coherent state and queue pair.
    let left_out = copy_tree(
        &host.project.join("data"),
        &root.join("project/data"),
        Source {
            live: Some(host),
            moving: true,
        },
    )?;
    let objects = Path::new("data").join(OBJECTS);
    repair_objects(
        &host.project.join(&objects),
        &root.join("project").join(&objects),
    )?;
    for (label, path) in &host.extra {
        let target = root.join("extra").join(label);
        let source = Source {
            live: None,
            moving: false,
        };
        copy_tree(path, &target, source)?;
        // An unmounted volume leaves an empty directory.
        let holds_files = WalkDir::new(&target)
            .into_iter()
            .any(|entry| entry.is_ok_and(|entry| entry.file_type().is_file()));
        ensure!(holds_files, "empty configured source");
    }
    check_links(&root)?;
    Ok(left_out)
}

pub fn validate(root: &Path) -> Result<()> {
    ensure!(
        root.join("project/worker-compose.yaml").is_file(),
        "missing compose file"
    );
    check_links(root)?;
    ensure!(
        broken_objects(&root.join("project/data").join(OBJECTS))?.is_empty(),
        "stored object without data"
    );
    for entry in WalkDir::new(root) {
        ensure_running()?;
        let entry = entry?;
        let p = entry.path();
        if entry.file_type().is_file()
            && !p.starts_with(root.join("project/data/storage"))
            && is_sqlite(p)?
        {
            let conn = Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            ensure!(
                conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))? == "ok",
                "restored SQLite check failed"
            );
        }
    }
    Ok(())
}
