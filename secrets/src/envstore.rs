//! The `env` store: a secret kept as an environment variable rather than in
//! the vault. Its value is the variable in the project's `.env`
//! (`<III_COMPOSE_DIR>/.env`) or, for a deploy that has none, in this
//! worker's own environment, read each time it is resolved. `secrets::set`
//! with `store: "env"` writes it to `.env`, leaving every other line as it
//! was.
//!
//! The vault records only who may read each variable (`EnvGrant`), never its
//! value.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::detect::{PROCESS_ENV_LOCATION, scan_dotenv};
use crate::error::SecretsError;
use crate::fsutil;
use crate::secret::SecretString;

/// A variable's current value and where it was read from.
#[derive(Debug, Clone)]
pub struct EnvValue {
    pub value: SecretString,
    /// The `.env` path, or [`PROCESS_ENV_LOCATION`].
    pub location: String,
}

/// Where the env store reads and writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvSource {
    /// The project's `.env`; `None` leaves only the process environment.
    pub dotenv: Option<PathBuf>,
    /// Fall back to this worker's environment (off in tests).
    pub process_env: bool,
}

pub(crate) struct PreparedEnv {
    pub(crate) replacement: fsutil::StagedFile,
    original: Option<fsutil::StagedFile>,
}

impl PreparedEnv {
    pub(crate) fn publish(self) -> std::io::Result<EnvRepair> {
        let target = self.replacement.target.clone();
        self.replacement.publish()?;
        Ok(EnvRepair {
            target,
            original: self.original,
        })
    }
}

pub(crate) struct EnvRepair {
    target: PathBuf,
    original: Option<fsutil::StagedFile>,
}

impl EnvRepair {
    pub(crate) fn sync(&self) -> std::io::Result<()> {
        fsutil::sync_parent(&self.target)
    }

    pub(crate) fn restore(self) -> std::io::Result<()> {
        match self.original {
            Some(staged) => staged.publish()?,
            None => std::fs::remove_file(&self.target)?,
        }
        fsutil::sync_parent(&self.target)
    }
}

impl EnvSource {
    /// Current values of `names`: `.env` first, the file being what the
    /// console edits; then this worker's environment. Blank values count as
    /// unset.
    pub fn read(&self, names: &[String]) -> BTreeMap<String, EnvValue> {
        let mut out = BTreeMap::new();
        if names.is_empty() {
            return out;
        }
        if let Some(path) = &self.dotenv
            && let Ok(text) = std::fs::read_to_string(path)
        {
            let text = Zeroizing::new(text);
            let location = path.display().to_string();
            for entry in scan_dotenv(&text) {
                if names.contains(&entry.key) && !entry.value.is_blank() {
                    // A later definition wins, as a dotenv loader reads it.
                    out.insert(
                        entry.key,
                        EnvValue {
                            value: entry.value,
                            location: location.clone(),
                        },
                    );
                } else if names.contains(&entry.key) {
                    out.remove(&entry.key);
                }
            }
        }
        if self.process_env {
            for name in names {
                if out.contains_key(name) {
                    continue;
                }
                if let Some(value) = std::env::var(name).ok().filter(|v| !v.trim().is_empty()) {
                    out.insert(
                        name.clone(),
                        EnvValue {
                            value: value.into(),
                            location: PROCESS_ENV_LOCATION.to_owned(),
                        },
                    );
                }
            }
        }
        out
    }

    pub fn read_one(&self, name: &str) -> Option<EnvValue> {
        self.read(&[name.to_owned()]).remove(name)
    }

    /// Set `name` in `.env` (created owner-only when missing). Returns the
    /// file's path.
    pub fn write(&self, name: &str, value: &SecretString) -> Result<String, SecretsError> {
        self.prepare(name, value)?
            .publish()
            .and_then(|published| published.sync())
            .map_err(|_| SecretsError::vault("could not persist the environment file"))?;
        Ok(self
            .dotenv
            .as_deref()
            .expect("prepared path")
            .display()
            .to_string())
    }

    /// Validate and prepare the update before changing the grant.
    pub(crate) fn prepare(
        &self,
        name: &str,
        value: &SecretString,
    ) -> Result<PreparedEnv, SecretsError> {
        let path = self.dotenv.as_deref().ok_or_else(|| {
            SecretsError::invalid_request(
                "this secrets worker has no project .env to write to (III_COMPOSE_DIR is not set)",
            )
        })?;
        let line = Zeroizing::new(assignment(name, value.expose())?);
        // Write through a symlink to the file it points at.
        let resolved = std::fs::canonicalize(path);
        if resolved.is_err() && path.is_symlink() {
            return Err(SecretsError::vault(
                "environment file link cannot be resolved",
            ));
        }
        let target = resolved.unwrap_or_else(|_| {
            // On the first write only the project directory exists. Resolve
            // that directory too, preserving symlinked project support.
            path.parent()
                .and_then(|dir| dir.canonicalize().ok())
                .zip(path.file_name())
                .map_or_else(|| path.to_path_buf(), |(parent, name)| parent.join(name))
        });
        let current = match std::fs::read_to_string(&target) {
            Ok(text) => Some(Zeroizing::new(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(SecretsError::vault(format!(
                    "{} could not be read: {}",
                    target.display(),
                    error.kind()
                )));
            }
        };
        let text = current.as_ref().map_or("", |v| v.as_str());
        let next = Zeroizing::new(upsert(text, name, &line));
        // A malformed quote must not change the meaning of another entry.
        let mut before = crate::detect::parse_dotenv(text);
        let mut after = crate::detect::parse_dotenv(&next);
        before.remove(name);
        if !after
            .remove(name)
            .is_some_and(|saved| saved.expose() == value.expose())
            || before.len() != after.len()
            || !before.iter().all(|(key, old)| {
                after
                    .get(key)
                    .is_some_and(|new| old.expose() == new.expose())
            })
        {
            return Err(SecretsError::vault("environment update did not round-trip"));
        }
        let stage = |bytes: &[u8]| {
            fsutil::StagedFile::new(&target, bytes)
                .map_err(|_| SecretsError::vault("could not stage the environment file"))
        };
        Ok(PreparedEnv {
            replacement: stage(next.as_bytes())?,
            original: current.map(|text| stage(text.as_bytes())).transpose()?,
        })
    }

    pub fn dotenv_path(&self) -> Option<&Path> {
        self.dotenv.as_deref()
    }
}

/// `NAME=value`, quoted only when it has to be, in a form that this worker's
/// parser and Compose's `env_file` reader both read back unchanged. A value
/// neither can hold (a line break, or both kinds of quote) is refused.
pub fn assignment(name: &str, value: &str) -> Result<String, SecretsError> {
    if value.contains(['\n', '\r', '\0']) {
        return Err(SecretsError::invalid_request(
            "a value kept in .env must be a single line; store it in the vault instead",
        ));
    }
    let bare = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./+:@=,%~^".contains(c));
    if bare {
        return Ok(format!("{name}={value}"));
    }
    if !value.contains('\'') {
        return Ok(format!("{name}='{value}'"));
    }
    if !value.contains(['"', '\\']) {
        return Ok(format!("{name}=\"{value}\""));
    }
    Err(SecretsError::invalid_request(
        "this value cannot be written to .env unambiguously; store it in the vault instead",
    ))
}

/// `text` with `name` defined once, by `line`: the first definition is
/// replaced in place and later ones are dropped; with none, an empty
/// commented placeholder (`# NAME=`) is replaced; otherwise `line` is
/// appended. Every other byte is kept.
pub fn upsert(text: &str, name: &str, line: &str) -> String {
    let entries = scan_dotenv(text);
    let spans: Vec<_> = entries
        .iter()
        .filter(|entry| entry.key == name)
        .map(|entry| &entry.span)
        .collect();
    let mut out = String::with_capacity(text.len() + line.len() + 1);
    if !spans.is_empty() {
        let mut at = 0;
        for (index, span) in spans.iter().enumerate() {
            out.push_str(&text[at..span.start]);
            if index == 0 {
                out.push_str(line);
                out.push('\n');
            }
            at = span.end;
        }
        out.push_str(&text[at..]);
        return out;
    }
    if let Some(span) = placeholder(text, name, &entries) {
        out.push_str(&text[..span.start]);
        out.push_str(line);
        out.push('\n');
        out.push_str(&text[span.end..]);
        return out;
    }
    out.push_str(text);
    if !text.is_empty() && !text.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(line);
    out.push('\n');
    out
}

/// The first comment line that is only `# NAME=` (optionally `export`ed):
/// what an env template leaves for a key to be filled in.
fn placeholder(
    text: &str,
    name: &str,
    entries: &[crate::detect::DotenvEntry],
) -> Option<std::ops::Range<usize>> {
    let mut start = 0;
    let mut definitions = entries.iter().peekable();
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        while definitions
            .peek()
            .is_some_and(|entry| entry.span.end <= start)
        {
            definitions.next();
        }
        if definitions
            .peek()
            .is_some_and(|entry| entry.span.contains(&start))
        {
            start = end;
            continue;
        }
        let body = line.trim();
        if let Some(comment) = body.strip_prefix('#') {
            let comment = comment.trim_start();
            let comment = comment
                .strip_prefix("export")
                .filter(|rest| rest.starts_with([' ', '\t']))
                .map_or(comment, str::trim_start);
            if comment
                .strip_prefix(name)
                .and_then(|rest| rest.trim_start().strip_prefix('='))
                .is_some_and(|rest| rest.trim().is_empty())
            {
                return Some(start..end);
            }
        }
        start = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::parse_dotenv;

    fn value_of(text: &str, name: &str) -> Option<String> {
        parse_dotenv(text)
            .get(name)
            .map(|value| value.expose().to_owned())
    }

    #[test]
    fn assignments_round_trip_through_both_readers() {
        for value in [
            "sk-ant-api03-abc_DEF.123",
            "has space",
            "with#hash",
            "it's",
            "dollar$sign",
            "a=b",
        ] {
            let line = assignment("K", value).unwrap();
            assert_eq!(value_of(&line, "K").as_deref(), Some(value), "{line}");
            // Compose's env_file reader: trim, split at the first '=', strip
            // one layer of matching quotes.
            let raw = line.split_once('=').unwrap().1.trim();
            let compose = raw
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .or_else(|| {
                    raw.strip_prefix('\'')
                        .and_then(|rest| rest.strip_suffix('\''))
                })
                .unwrap_or(raw);
            assert_eq!(compose, value, "{line}");
        }
        for value in ["two\nlines", "both ' and \"", "back\\slash'"] {
            assert!(assignment("K", value).is_err(), "{value:?}");
        }
    }

    #[test]
    fn upsert_replaces_in_place_and_keeps_everything_else() {
        let text = "# keys\nA=1\nexport B=\"old\" # note\nC=3\nB=dup\n";
        let next = upsert(text, "B", "B=new");
        assert_eq!(next, "# keys\nA=1\nB=new\nC=3\n");
        assert_eq!(value_of(&next, "B").as_deref(), Some("new"));
        // A multi-line quoted definition is replaced whole.
        let text = "A=\"one\ntwo\"\nC=3";
        assert_eq!(upsert(text, "A", "A=x"), "A=x\nC=3");
    }

    #[test]
    fn template_comments_are_only_recognized_between_definitions() {
        for q in ['\'', '"'] {
            let text = format!("TEXT={q}first\n# SAMPLE=\nlast{q}\n");
            for suffix in ["", "# export SAMPLE=\n"] {
                let output = upsert(&format!("{text}{suffix}"), "SAMPLE", "SAMPLE=example");
                assert_eq!(output, format!("{text}SAMPLE=example\n"));
                assert_eq!(value_of(&text, "TEXT"), value_of(&output, "TEXT"));
                assert_eq!(value_of(&output, "SAMPLE").as_deref(), Some("example"));
            }
        }
    }

    #[test]
    fn upsert_fills_a_placeholder_or_appends() {
        let text = "# Paste one key\n# MOONSHOT_API_KEY=\n# XAI_API_KEY=xai-example\nA=1";
        let next = upsert(text, "MOONSHOT_API_KEY", "MOONSHOT_API_KEY=sk-1");
        assert_eq!(
            next,
            "# Paste one key\nMOONSHOT_API_KEY=sk-1\n# XAI_API_KEY=xai-example\nA=1"
        );
        // A commented example with a value is documentation, not a slot.
        let next = upsert(text, "XAI_API_KEY", "XAI_API_KEY=xai-2");
        assert!(next.ends_with("A=1\nXAI_API_KEY=xai-2\n"), "{next}");
        assert_eq!(upsert("", "A", "A=1"), "A=1\n");
    }

    #[cfg(unix)]
    #[test]
    fn an_unresolved_environment_link_is_left_intact() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(".env");
        std::os::unix::fs::symlink("missing", &path).unwrap();
        let source = EnvSource {
            dotenv: Some(path.clone()),
            process_env: false,
        };
        assert!(source.write("A", &"example".into()).is_err());
        assert_eq!(std::fs::read_link(path).unwrap(), Path::new("missing"));
    }

    #[cfg(unix)]
    #[test]
    fn the_first_write_can_use_a_symlinked_project() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("project");
        let alias = root.path().join("alias");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &alias).unwrap();
        let source = EnvSource {
            dotenv: Some(alias.join(".env")),
            process_env: false,
        };
        source.write("A", &"example".into()).unwrap();
        assert_eq!(
            std::fs::read_to_string(real.join(".env")).unwrap(),
            "A=example\n"
        );
    }

    #[test]
    fn read_prefers_dotenv_then_the_process_environment() {
        const CHILD: &str = "III_EDITION_2024_ENV_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let module = module_path!().split_once("::").unwrap().1;
            let test_name = format!("{module}::read_prefers_dotenv_then_the_process_environment");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &test_name, "--nocapture"])
                .env(CHILD, "1")
                .env("SECRETS_ENVSTORE_TEST_B", "from-process")
                .output()
                .expect("start isolated environment test");
            assert!(
                output.status.success(),
                "isolated environment test failed: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "isolated test did not execute"
            );
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env");
        std::fs::write(&path, "A=from-file\nB=\nA=later-wins\n").unwrap();
        let source = EnvSource {
            dotenv: Some(path.clone()),
            process_env: true,
        };
        let names = vec![
            "A".to_owned(),
            "B".to_owned(),
            "SECRETS_ENVSTORE_TEST_B".to_owned(),
        ];
        let values = source.read(&names);
        assert_eq!(values["A"].value.expose(), "later-wins");
        assert_eq!(values["A"].location, path.display().to_string());
        assert!(!values.contains_key("B"), "blank is unset");
        assert_eq!(
            values["SECRETS_ENVSTORE_TEST_B"].location,
            PROCESS_ENV_LOCATION
        );
    }

    #[test]
    fn write_creates_an_owner_only_file_and_rewrites_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env");
        let source = EnvSource {
            dotenv: Some(path.clone()),
            process_env: false,
        };
        source.write("A", &"first-value".into()).unwrap();
        std::fs::write(&path, "# comment\nA=first-value\nZ=keep\n").unwrap();
        source.write("A", &"second value".into()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# comment\nA='second value'\nZ=keep\n"
        );
        #[cfg(unix)]
        assert_eq!(fsutil::mode_of(&path).unwrap(), fsutil::FILE_MODE);
        let none = EnvSource {
            dotenv: None,
            process_env: false,
        };
        assert!(none.write("A", &"v".into()).is_err());
    }
}
