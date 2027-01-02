//! The skills a person keeps for their other coding agents, in Claude Code too.
//!
//! Codex and most others read `~/.agents/skills`, Claude Code doesn't. It loads
//! the skills of a folder it is started with (`--add-dir`), under their own
//! names, through links, and one that it has already only once (tried with
//! 2.1.358). So the worker keeps a folder with nothing in it but a link to each
//! skill Claude Code lacks. Nothing is written into the person's own folders.
//!
//! Claude Code asks before it writes through a link, also while it accepts
//! edits: the file itself is outside of its folders (tried with its Edit and
//! Write and with sed, cp, mv, rm, touch, mkdir and `>` in a shell).
//!
//! Only the way over the stream has it: a background session doesn't start with
//! a folder the person hasn't said they trust.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{Error, ErrorKind, Result};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use sha2::{Digest, Sha256};

/// Two conversations can start at once.
static MAKING: Mutex<()> = Mutex::new(());

/// The folder to start Claude Code with, whose settings are in `config_dir`:
/// it has those skills of `from` that aren't there. `None` when none is missing.
pub(crate) fn folder(from: &Path, config_dir: &Path, state_dir: &Path) -> Result<Option<PathBuf>> {
    let own = config_dir.join("skills");
    let missing: BTreeMap<OsString, PathBuf> = std::fs::read_dir(from)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| (entry.file_name(), entry.path()))
        .filter(|(name, path)| {
            path.join("SKILL.md").is_file() && own.join(name).symlink_metadata().is_err()
        })
        .collect();
    let _making = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    let root = place(config_dir, state_dir);
    let skills = root.join(".claude").join("skills");
    if missing.is_empty() && !skills.is_dir() {
        return Ok(None);
    }
    let folders = [root.clone(), root.join(".claude"), skills.clone()];
    std::fs::create_dir_all(&skills)?;
    nothing_else(&root)?;
    let mode = |mode| {
        let set =
            |folder: &PathBuf| std::fs::set_permissions(folder, PermissionsExt::from_mode(mode));
        folders.iter().try_for_each(set)
    };
    mode(0o700)?;
    let made = links(&skills, &missing);
    // Every chat's Claude Code loads what is in there: nobody else adds to it.
    mode(0o500)?;
    made?;
    nothing_else(&root)?;
    Ok((!missing.is_empty()).then_some(root))
}

/// Where that folder lies: one for each account's, as what is missing can differ.
pub(crate) fn place(config_dir: &Path, state_dir: &Path) -> PathBuf {
    let account = format!(
        "{:x}",
        Sha256::digest(config_dir.as_os_str().as_encoded_bytes())
    );
    state_dir.join("more-skills").join(&account[..16])
}

/// Claude Code loads more of a folder than its skills (settings, agents,
/// commands, a CLAUDE.md): down to them there is only what the worker made.
fn nothing_else(root: &Path) -> Result<()> {
    let claude = root.join(".claude");
    for (folder, name) in [(root, ".claude"), (&claude, "skills")] {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            // A link to a folder is none.
            if entry.file_name() != name || !entry.file_type()?.is_dir() {
                return Err(not_ours(&entry.path()));
            }
        }
    }
    Ok(())
}

fn not_ours(path: &Path) -> Error {
    let what = format!("{} is none of the worker's", path.display());
    Error::new(ErrorKind::AlreadyExists, what)
}

/// Makes `folder` have these links and nothing else.
fn links(folder: &Path, wanted: &BTreeMap<OsString, PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_symlink() {
            return Err(not_ours(&path));
        }
        if wanted.get(&entry.file_name()) != std::fs::read_link(&path).ok().as_ref() {
            std::fs::remove_file(&path)?;
        }
    }
    for (name, skill) in wanted {
        let link = folder.join(name);
        if link.symlink_metadata().is_err() {
            symlink(skill, link)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(folder: &Path, name: &str) {
        std::fs::create_dir_all(folder.join(name)).unwrap();
        std::fs::write(folder.join(name).join("SKILL.md"), "").unwrap();
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(folder.join(".claude/skills")).unwrap();
        let name = |entry: std::fs::DirEntry| entry.file_name().into_string().unwrap();
        let mut names: Vec<_> = entries.flatten().map(name).collect();
        names.sort();
        names
    }

    // Prevents: a skill Claude Code has twice, one that is gone and still
    // offered, and a folder that anything can put a skill for every chat into.
    #[test]
    fn it_has_what_claude_code_lacks_and_nothing_else() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let (from, claude, state) = (root.join("agents"), root.join("claude"), root.join("state"));
        let made = || folder(&from, &claude, &state).unwrap();
        assert_eq!(made(), None);
        for name in ["one", "two", "both"] {
            skill(&from, name);
        }
        std::fs::create_dir(from.join("no-skill")).unwrap();
        skill(&claude.join("skills"), "both");
        let at = made().unwrap();
        assert_eq!(names(&at), ["one", "two"]);
        assert!(at.join(".claude/skills/one/SKILL.md").is_file());
        let mode = at.join(".claude/skills").metadata().unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o500);
        // Not the person's own folder.
        assert_eq!(std::fs::read_dir(claude.join("skills")).unwrap().count(), 1);

        std::fs::remove_dir_all(from.join("one")).unwrap();
        skill(&from, "three");
        assert_eq!(made().as_ref(), Some(&at));
        assert_eq!(names(&at), ["three", "two"]);
        assert_ne!(
            folder(&from, &root.join("other"), &state).unwrap(),
            Some(at.clone())
        );

        for name in ["two", "three", "both"] {
            std::fs::remove_dir_all(from.join(name)).unwrap();
        }
        assert_eq!(made(), None);
        assert!(names(&at).is_empty());
        writable(&state);
    }

    // Prevents: anything but those links loaded for every chat, such as a hook in
    // a settings file somebody put beside them.
    #[test]
    fn with_something_else_in_it_it_is_not_used() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let (from, state) = (root.join("agents"), root.join("state"));
        skill(&from, "one");
        for planted in [
            "CLAUDE.md",
            ".mcp.json",
            ".claude/settings.json",
            ".claude/agents/a.md",
            ".claude/commands/c.md",
            ".claude/skills/planted/SKILL.md",
        ] {
            let at = folder(&from, root, &state).unwrap().unwrap();
            writable(&state);
            let file = at.join(planted);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            assert!(folder(&from, root, &state).is_err(), "{planted}");
            writable(&state);
            std::fs::remove_dir_all(&state).unwrap();
        }
    }

    // Prevents: another folder's settings loaded, and its rights changed, because
    // it stands in the place of the worker's.
    #[test]
    fn a_link_in_place_of_its_own_folder_is_not_followed() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let (from, state) = (root.join("agents"), root.join("state"));
        skill(&from, "one");
        let at = folder(&from, root, &state).unwrap().unwrap();
        writable(&state);
        let other = root.join("other");
        std::fs::create_dir_all(other.join("skills")).unwrap();
        std::fs::remove_dir_all(at.join(".claude")).unwrap();
        symlink(&other, at.join(".claude")).unwrap();
        assert!(folder(&from, root, &state).is_err());
        let mode = other.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o200, 0o200);
        assert_eq!(std::fs::read_dir(other.join("skills")).unwrap().count(), 0);
    }

    /// So that the test's folder can be removed.
    fn writable(state: &Path) {
        for account in std::fs::read_dir(state.join("more-skills"))
            .unwrap()
            .flatten()
        {
            for folder in ["", ".claude", ".claude/skills"] {
                let folder = account.path().join(folder);
                std::fs::set_permissions(folder, PermissionsExt::from_mode(0o700)).unwrap();
            }
        }
    }
}
