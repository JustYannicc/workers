//! Runtime config managed by the `configuration` worker. `config.yaml` is the
//! seed installed as `initial_value` on first registration; the live value from
//! the configuration worker is authoritative thereafter and hot-reloads.
//!
//! `engine_url` is intentionally NOT here — it is bootstrap (you need it to
//! reach the configuration worker), so it stays on the `--url` CLI flag.
//!
//! The GitHub token is best a `secret://NAME` reference, resolved through the
//! `secrets` worker and re-read when it changes (see [`crate::token`]). The seed's
//! `${GH_TOKEN}` is expanded by [`Config::load`] from this worker's
//! environment, and the expanded value is what the configuration entry holds.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Config {
    /// Persistent PR webhook monitoring. Disabled by default; activation requires restart.
    pub webhooks: crate::webhooks::WebhookConfig,
    /// Where the pictures and videos of pull requests are kept once read.
    pub media: MediaConfig,
    /// Path to the `gh` binary. Empty = resolve `gh` on PATH.
    pub gh_executable: String,
    /// GitHub token set as GH_TOKEN on every child gh process: a
    /// `secret://NAME` or `env://NAME` reference resolved through the secrets
    /// worker and re-read when it changes (this worker must be among its consumers), or
    /// the token itself. Empty = the child inherits the worker's environment
    /// (ambient `gh auth login` state or an already-exported GH_TOKEN).
    pub token: String,
    /// `token` is the one gh has for the host a call goes to, an enterprise
    /// host too. Never configured: see `reads::who::Account::alone`.
    #[serde(skip)]
    pub pinned: bool,
    /// Other hosts that a call may name, as in `ghe.example.com/owner/name`:
    /// each as gh takes it, with its port when it has one. Empty = a call
    /// names `owner/name` only, on the host gh itself uses (github.com, or
    /// `GH_HOST` of the worker's environment). gh sends its enterprise token
    /// (`GH_ENTERPRISE_TOKEN`) to every host listed here.
    pub allowed_hosts: Vec<String>,
    /// Where every write that otherwise runs by itself leaves the decision to a
    /// person, and where nothing is opened, edited or merged. Only in force when the
    /// worker was started with `--repository-rules`.
    pub repository_rules: RepositoryRules,
    /// Timeout applied when a call does not pass `timeout_ms`, in ms.
    pub default_timeout_ms: u64,
    /// Upper clamp for any per-call `timeout_ms`, in ms.
    pub max_timeout_ms: u64,
    /// Per-stream (stdout/stderr) capture cap in bytes; output beyond it is
    /// dropped and flagged `stdout_truncated` / `stderr_truncated`.
    pub max_output_bytes: usize,
}

/// Repositories as `owner/name`, or `owner/*` for all of an owner's. `ask` is for where
/// nothing is written without a person, and `ask_merge` for where a merge deploys and
/// everything before it is harmless. While one of `ask` and `refuse` is missing, or an
/// entry of `ask` is not known at GitHub, a person is asked everywhere; while one of
/// `refuse` is not, nothing is opened, edited or merged. An empty list is `[]`, and no
/// default sets one. Read anew for every call.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct RepositoryRules {
    /// Where a person is asked before anything is written: `github::pr::create`,
    /// `github::issue::comment` and every other such function refuses, and the one
    /// with `-any` in its name does it.
    pub ask: Option<Vec<String>>,
    /// Where no pull request and no issue is opened, edited or merged at all, such as
    /// projects that take no work by AI. For any other write it counts like `ask`.
    pub refuse: Option<Vec<String>>,
    /// Where a person is asked before a merge, and before nothing else:
    /// `github::pr::merge` refuses there, and `github::pr::merge-any` does it. It can be
    /// left out. While it can't be read, or an entry is not known at GitHub, a person is
    /// asked about every merge, wherever it is. With nothing in its place it counts as
    /// left out.
    #[serde(deserialize_with = "whatever_is_listed")]
    pub ask_merge: Option<Vec<String>>,
    /// Where a bot lands what is merged: `github::pr::merge` puts it into the
    /// bot's queue there.
    pub queue: Option<Vec<Landing>>,
    /// What a merge deploys there that GitHub does not show. It is said before a
    /// merge and with its answer, and decides nothing.
    pub deploys: Option<Vec<Deploy>>,
}

/// A list, where what is none stays as an entry that nobody can read: whoever goes by
/// the list asks then, and all other settings go on.
fn whatever_is_listed<'de, D>(given: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    let entry = |one: Value| match one {
        Value::String(name) => name,
        other => other.to_string(),
    };
    Ok(match Value::deserialize(given)? {
        Value::Null => None,
        Value::Array(all) => Some(all.into_iter().map(entry).collect()),
        other => Some(vec![format!("{NO_LIST}{}", entry(other))]),
    })
}

/// Before what stands where a list belongs. No repository has a name like that.
pub(crate) const NO_LIST: &str = "no list: ";

/// For each key of `repository_rules` that is none of the worker's, once: it is left out,
/// and a list with a misspelled name asks nobody.
fn name_unknown_rules(rules: &Value) {
    static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let known = serde_json::to_value(RepositoryRules::default()).unwrap_or_default();
    let given = rules.as_object().into_iter().flatten().map(|(key, _)| key);
    // That one has its own words.
    for key in given.filter(|key| known.get(key).is_none() && *key != "merge") {
        let mut said = SAID.lock().unwrap_or_else(PoisonError::into_inner);
        if said.insert(key.clone()) {
            tracing::warn!("repository_rules.{key} is no setting of this worker, and is not read");
        }
    }
}

/// What a merge into a repository sets off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Deploy {
    /// `owner/name`, as GitHub has it now.
    pub repository: String,
    /// In a few words, as in `the shop on example.com`.
    pub what: String,
}

/// How a landing bot is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Landing {
    /// `owner/name`.
    pub repository: String,
    /// The label that the bot waits for.
    pub label: String,
    /// What is commented first, in one line and with nobody's name: `{head}` in
    /// it becomes the whole id of the commit.
    pub comment: String,
}

/// The disk cache of `github::pr::artifact-media`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct MediaConfig {
    /// A folder of its own: the worker keeps it readable by its user alone and
    /// deletes files in it.
    pub path: String,
    /// The most it holds, in MB (200 at most). The files read longest ago
    /// leave first.
    pub max_mb: u64,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            path: "./data/github-media".into(),
            max_mb: crate::reads::media::KEPT_MB,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            webhooks: Default::default(),
            media: Default::default(),
            gh_executable: String::new(),
            token: String::new(),
            pinned: false,
            allowed_hosts: Vec::new(),
            repository_rules: RepositoryRules::default(),
            default_timeout_ms: 30_000,
            max_timeout_ms: 120_000,
            max_output_bytes: 1_048_576,
        }
    }
}

impl Config {
    /// Load the seed from a YAML file, expanding `${NAME}` against the process
    /// environment first (an unset var expands to empty). Missing file yields
    /// defaults; a parse error propagates so a typo fails the worker fast.
    pub fn load(path: &str) -> anyhow::Result<Config> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(serde_yaml_ng::from_str(&expand_env(&text))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Resolve the gh binary: the configured path, or `gh` on PATH.
    pub fn gh_bin(&self) -> String {
        if self.gh_executable.is_empty() {
            "gh".to_string()
        } else {
            self.gh_executable.clone()
        }
    }

    /// Per-call timeout: the requested value (or the default), clamped to
    /// `max_timeout_ms`.
    pub fn resolve_timeout(&self, requested: Option<u64>) -> u64 {
        requested
            .unwrap_or(self.default_timeout_ms)
            .min(self.max_timeout_ms)
    }

    pub fn json_schema() -> Value {
        let root = schemars::r#gen::SchemaGenerator::default().into_root_schema_for::<Config>();
        serde_json::to_value(root).expect("config schema serializes")
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("config serializes")
    }

    /// Parse a value fetched from the configuration worker (already env-expanded
    /// by the worker; this does not re-expand).
    pub fn from_json(value: &Value) -> anyhow::Result<Config> {
        let config: Self = serde_json::from_value(value.clone())?;
        config.webhooks.notifications.validate()?;
        if !value["repository_rules"]["merge"].is_null() {
            // The entry is read for every call.
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!("{OLD_MERGE}"));
        }
        name_unknown_rules(&value["repository_rules"]);
        if !crate::webhooks::valid_watch_days(config.webhooks.max_watch_days) {
            anyhow::bail!(
                "webhooks.max_watch_days must be 1..=30 (tunnel leases last at most 30 days)"
            );
        }
        if config.webhooks.orphan_grace_minutes > crate::webhooks::MAX_ORPHAN_GRACE_MINUTES {
            anyhow::bail!("webhooks.orphan_grace_minutes must be 0..=1440");
        }
        Ok(config)
    }
}

/// For whoever still has the list of an earlier version.
const OLD_MERGE: &str = "repository_rules.merge is not read any more and can go: github::pr::merge runs in every repository that nobody but the signed-in account can write to. To be asked about one, put it on repository_rules.ask_merge, or on ask to be asked about every write there.";

/// Expand `${NAME}` occurrences against the process environment. An unset
/// variable expands to empty (with a warning); a `${` without a closing `}`
/// is left verbatim.
fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => tracing::warn!(var = %name, "config references undefined env var"),
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str("${");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
