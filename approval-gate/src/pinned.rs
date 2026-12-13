//! What a stored configuration entry cannot change: the decider keys and the
//! base of the floor, read once at start from a file (`--pinned`).
//!
//! Anything that can call `configuration::set` on the gate's entry (any
//! worker, a console page, a shell) could otherwise remove `decider_keys`,
//! and with them every signature, or empty `never` and `always_ask`. So with
//! a pinned file:
//!
//! - `decider_keys` come from the file alone; a stored value is ignored,
//!   whether it names no keys, other keys or more keys;
//! - `never` and `always_ask` are the file's lists plus whatever the stored
//!   entry adds: a stored entry can tighten the floor, never loosen it.
//!
//! Changing the keys or loosening the floor takes a new file and a restart.
//! Without a pinned file there are no keys, and the floor is the stored
//! entry's, as before. A file that cannot be read, parsed or validated stops
//! the gate at start: running without what it pins would be a gate without
//! its keys or floor.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::WorkerConfig;
use crate::signed::DeciderKey;

/// The lists a pinned file sets; every other key in it (a seed holds the
/// whole configuration) is left to the stored entry.
#[derive(Debug, Default, Deserialize)]
struct PinnedFile {
    #[serde(default)]
    never: Vec<String>,
    #[serde(default)]
    always_ask: Vec<String>,
    #[serde(default)]
    decider_keys: Vec<DeciderKey>,
}

/// What the gate pinned at start, and what `approval::pinned` reports.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct Pinned {
    /// Whether the gate started with a pinned file. False: no keys, and the
    /// floor is the stored entry's.
    pub pinned: bool,
    /// The keys every decision must be signed with (public keys only).
    pub decider_keys: Vec<DeciderKey>,
    /// The base of `never`, which no stored entry removes from.
    pub never: Vec<String>,
    /// The base of `always_ask`, which no stored entry removes from.
    pub always_ask: Vec<String>,
}

fn joined(base: &[String], added: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(base.len() + added.len());
    for item in base.iter().chain(added) {
        if !out.contains(item) {
            out.push(item.clone());
        }
    }
    out
}

impl Pinned {
    /// Read and check a pinned file: its patterns and keys must be valid as
    /// a configuration's are.
    pub fn from_file(path: &str) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
        Self::from_yaml(&raw)
    }

    pub fn from_yaml(yaml: &str) -> Result<Self, String> {
        let file: PinnedFile =
            serde_yaml_ng::from_str(yaml).map_err(|e| format!("yaml parse: {e}"))?;
        // The same checks a configuration gets, so a pinned list with one bad
        // pattern is refused as a whole, as a stored one is.
        WorkerConfig {
            never: file.never.clone(),
            always_ask: file.always_ask.clone(),
            decider_keys: file.decider_keys.clone(),
            ..WorkerConfig::default()
        }
        .checked()?;
        Ok(Self {
            pinned: true,
            decider_keys: file.decider_keys,
            never: file.never,
            always_ask: file.always_ask,
        })
    }

    /// The configuration the gate runs: `cfg` (fetched or reloaded from the
    /// stored entry) with the keys replaced by the pinned ones and the floor
    /// the pinned lists plus what `cfg` adds.
    pub fn apply(&self, mut cfg: WorkerConfig) -> WorkerConfig {
        if cfg.decider_keys != self.decider_keys && !cfg.decider_keys.is_empty() {
            tracing::warn!(
                "the stored configuration entry names decider_keys; they are ignored: the keys come from the pinned file alone"
            );
        }
        let dropped = |pinned: &[String], stored: &[String]| {
            pinned.iter().filter(|g| !stored.contains(g)).count()
        };
        let (never_dropped, ask_dropped) = (
            dropped(&self.never, &cfg.never),
            dropped(&self.always_ask, &cfg.always_ask),
        );
        if never_dropped + ask_dropped > 0 {
            tracing::warn!(
                never_dropped,
                ask_dropped,
                "the stored configuration entry leaves out pinned floor globs; they stay: a stored entry only adds to the floor"
            );
        }
        cfg.decider_keys = self.decider_keys.clone();
        cfg.never = joined(&self.never, &cfg.never);
        cfg.always_ask = joined(&self.always_ask, &cfg.always_ask);
        cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssh_key::PrivateKey;
    use ssh_key::private::Ed25519Keypair;

    fn line(seed: [u8; 32]) -> String {
        PrivateKey::from(Ed25519Keypair::from_seed(&seed))
            .public_key()
            .to_openssh()
            .unwrap()
    }

    fn pinned() -> Pinned {
        Pinned::from_yaml(&format!(
            "default_mode: full\nnever:\n  - \"secrets::*\"\nalways_ask:\n  - \"shell::*\"\ndecider_keys:\n  - id: laptop\n    public_key: \"{}\"\n",
            line([7; 32])
        ))
        .unwrap()
    }

    #[test]
    fn a_pinned_file_is_checked_as_a_configuration_is() {
        assert!(Pinned::from_yaml("never:\n  - \"\"\n").is_err());
        assert!(
            Pinned::from_yaml("decider_keys:\n  - id: x\n    public_key: \"not a key\"\n")
                .unwrap_err()
                .contains("decider_keys")
        );
        let p = pinned();
        assert!(p.pinned);
        assert_eq!(p.never, vec!["secrets::*".to_string()]);
        assert_eq!(p.decider_keys[0].id, "laptop");
    }

    #[test]
    fn a_stored_entry_without_keys_changes_no_key() {
        let cfg = pinned().apply(WorkerConfig::default());
        assert_eq!(cfg.decider_keys, pinned().decider_keys);
    }

    #[test]
    fn a_stored_entry_with_other_keys_changes_no_key() {
        let other = DeciderKey {
            id: "intruder".into(),
            public_key: line([9; 32]),
            user_verification: false,
        };
        let cfg = pinned().apply(WorkerConfig {
            decider_keys: vec![other],
            ..WorkerConfig::default()
        });
        assert_eq!(cfg.decider_keys, pinned().decider_keys);
    }

    #[test]
    fn a_stored_entry_with_an_emptied_floor_keeps_the_pinned_floor() {
        let cfg = pinned().apply(WorkerConfig {
            never: vec![],
            always_ask: vec![],
            ..WorkerConfig::default()
        });
        assert_eq!(cfg.never, vec!["secrets::*".to_string()]);
        assert_eq!(cfg.always_ask, vec!["shell::*".to_string()]);
    }

    #[test]
    fn a_stored_entry_may_add_to_the_floor() {
        let cfg = pinned().apply(WorkerConfig {
            never: vec!["secrets::*".into(), "kanban::*".into()],
            always_ask: vec!["browser::*".into()],
            ..WorkerConfig::default()
        });
        assert_eq!(
            cfg.never,
            vec!["secrets::*".to_string(), "kanban::*".to_string()]
        );
        assert_eq!(
            cfg.always_ask,
            vec!["shell::*".to_string(), "browser::*".to_string()]
        );
    }

    #[test]
    fn without_a_pinned_file_there_are_no_keys_and_the_floor_is_stored() {
        let key = DeciderKey {
            id: "k".into(),
            public_key: line([7; 32]),
            user_verification: true,
        };
        let stored = WorkerConfig {
            never: vec!["secrets::*".into()],
            decider_keys: vec![key],
            ..WorkerConfig::default()
        };
        let cfg = Pinned::default().apply(stored);
        assert!(cfg.decider_keys.is_empty());
        assert_eq!(cfg.never, vec!["secrets::*".to_string()]);
    }

    /// On a running gate: a `configuration::set` of the gate's entry
    /// without keys, with other keys, or with an emptied floor changes
    /// neither the keys nor the pinned floor, and `approval::pinned` says
    /// what is pinned.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_configuration_write_changes_neither_keys_nor_floor() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};
        use serde_json::json;

        with_stack(
            BootOpts::needs_approval().with_pinned(pinned()),
            |stack| async move {
                let id = crate::configuration::config_id();
                let other = json!([{ "id": "intruder", "public_key": line([9; 32]) }]);
                for (limit, value) in [
                    (7, json!({ "grant_reask_limit": 7 })),
                    (8, json!({ "grant_reask_limit": 8, "decider_keys": other })),
                    (
                        9,
                        json!({ "grant_reask_limit": 9, "never": [], "always_ask": [] }),
                    ),
                ] {
                    call(
                        &stack.iii,
                        "configuration::set",
                        json!({ "id": id, "value": value }),
                    )
                    .await
                    .unwrap();
                    let config = stack.config.clone();
                    assert!(
                        wait_for(5_000, || config
                            .try_read()
                            .is_ok_and(|c| c.grant_reask_limit == limit))
                        .await,
                        "the write of {limit} was not reloaded"
                    );
                    let now = stack.config.read().await.clone();
                    assert_eq!(now.decider_keys, pinned().decider_keys, "after {limit}");
                    assert!(
                        now.never.contains(&"secrets::*".to_string()),
                        "after {limit}"
                    );
                    assert!(
                        now.always_ask.contains(&"shell::*".to_string()),
                        "after {limit}"
                    );
                }
                let report = call(&stack.iii, "approval::pinned", json!({}))
                    .await
                    .unwrap();
                assert_eq!(report["pinned"], json!(true));
                assert_eq!(report["decider_keys"][0]["id"], json!("laptop"));
                assert_eq!(report["never"], json!(["secrets::*"]));
            },
        )
        .await;
    }
}
