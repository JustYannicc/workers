//! What a stored configuration entry cannot change: the decider keys and the
//! base of the floor, read once at start from a file (`--pinned`).
//!
//! Anything that can call `configuration::set` on the gate's entry (any
//! worker, a console page, a shell) could otherwise remove `decider_keys`,
//! and with them every signature, or empty `never`, `always_ask` and
//! `ask_each_time`. So with
//! a pinned file:
//!
//! - `decider_keys` come from the file alone; a stored value is ignored,
//!   whether it names no keys, other keys or more keys;
//! - `never`, `always_ask` and `ask_each_time` are the file's lists plus
//!   whatever the stored entry adds: a stored entry can tighten the floor,
//!   never loosen it;
//! - `policy` is the file's, or none when it names none: a policy is sent
//!   every call's arguments, so a stored entry may not point it elsewhere.
//!
//! Changing the keys or loosening the floor takes a new file and a restart.
//! Without a pinned file there are no keys, and the floor is the stored
//! entry's, as before. A file that cannot be read, parsed or validated stops
//! the gate at start: running without what it pins would be a gate without
//! its keys or floor. So does one that pins nothing (no keys and no floor), a
//! top-level key no configuration has (a typo such as `decider_key`), and a
//! `${VAR}` in what it pins, which is not expanded here as the seed is.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::{PolicyConfig, WorkerConfig};
use crate::signed::DeciderKey;

/// What a pinned file sets: the keys, the floor's base and the policy; every
/// other key in it (a seed holds the whole configuration) is left to the
/// stored entry.
#[derive(Debug, Default, Deserialize)]
struct PinnedFile {
    #[serde(default)]
    never: Vec<String>,
    #[serde(default)]
    always_ask: Vec<String>,
    #[serde(default)]
    ask_each_time: Vec<String>,
    #[serde(default)]
    decider_keys: Vec<DeciderKey>,
    #[serde(default)]
    policy: Option<PolicyConfig>,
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
    /// The base of `ask_each_time`, which no stored entry removes from.
    pub ask_each_time: Vec<String>,
    /// The policy function every call no rule matched goes to, or none.
    pub policy: Option<PolicyConfig>,
}

/// What the gate pinned, and whether the stored entry it last read was not
/// applied (it did not parse or validate, or could not be registered or
/// read): at start the gate then runs on the pinned file over its seed, and
/// says so through `approval::pinned`.
#[derive(Debug, Default)]
pub struct PinState {
    pub pinned: Pinned,
    refused: std::sync::Mutex<Option<String>>,
    /// The key that signs a consume's approved answer (`--receipt-key`).
    receipt_key: Option<crate::receipt_key::ReceiptKey>,
}

/// What `approval::pinned` answers.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PinnedReport {
    #[serde(flatten)]
    pub pinned: Pinned,
    /// Why the stored configuration entry was not applied, by the kind of
    /// failure only: `value refused` when the last one read did not parse or
    /// validate, or could not be read because of what is stored; `not read`
    /// when it could not be read at all (a worker down, an entry moved away),
    /// which the gate keeps retrying; and the start's and the retries' own
    /// notes. Absent once an entry is applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_entry_refused: Option<String>,
    /// The public half of the receipt key (`--receipt-key`) as SPKI PEM
    /// (`-----BEGIN PUBLIC KEY-----` …), present only when a key is loaded.
    /// A deployment checks it against the file it gives workers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt_key: Option<String>,
}

impl PinState {
    pub fn new(pinned: Pinned) -> Self {
        Self {
            pinned,
            refused: Default::default(),
            receipt_key: None,
        }
    }

    /// The same, signing approved consume answers with `key`.
    pub fn with_receipt_key(mut self, key: Option<crate::receipt_key::ReceiptKey>) -> Self {
        self.receipt_key = key;
        self
    }

    /// The receipt key, when one was loaded.
    pub fn receipt_key(&self) -> Option<&crate::receipt_key::ReceiptKey> {
        self.receipt_key.as_ref()
    }

    pub fn apply(&self, cfg: WorkerConfig) -> WorkerConfig {
        self.pinned.apply(cfg)
    }

    /// Note why the stored entry was refused, or that the last one applied.
    pub fn stored_entry(&self, refused: Option<String>) {
        *self.refused.lock().unwrap_or_else(|p| p.into_inner()) = refused;
    }

    pub fn report(&self) -> PinnedReport {
        PinnedReport {
            pinned: self.pinned.reported(),
            stored_entry_refused: self
                .refused
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone(),
            receipt_key: self
                .receipt_key
                .as_ref()
                .map(|key| key.public_pem().to_string()),
        }
    }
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

/// The top-level keys a configuration has.
fn config_keys() -> Vec<String> {
    schemars::schema_for!(WorkerConfig)
        .schema
        .object
        .map(|o| o.properties.keys().cloned().collect())
        .unwrap_or_default()
}

impl Pinned {
    /// What `approval::pinned` answers: the same, each key as its type and
    /// key material only, without the comment a key line ends with (often a
    /// user and host).
    pub fn reported(&self) -> Self {
        let mut out = self.clone();
        for key in &mut out.decider_keys {
            key.public_key = key
                .public_key
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
        }
        out
    }

    /// Read and check a pinned file: its patterns and keys must be valid as
    /// a configuration's are.
    pub fn from_file(path: &str) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
        Self::from_yaml(&raw)
    }

    pub fn from_yaml(yaml: &str) -> Result<Self, String> {
        let doc: serde_yaml_ng::Value =
            serde_yaml_ng::from_str(yaml).map_err(|e| format!("yaml parse: {e}"))?;
        let serde_yaml_ng::Value::Mapping(fields) = &doc else {
            return Err("the pinned file is not a mapping of configuration keys".into());
        };
        let known = config_keys();
        for key in fields.keys() {
            let name = key.as_str().unwrap_or_default();
            if !known.iter().any(|k| k == name) {
                return Err(format!(
                    "the pinned file has {name:?}, which no configuration has (a typo?)"
                ));
            }
        }
        let mut file: PinnedFile =
            serde_yaml_ng::from_value(doc).map_err(|e| format!("yaml parse: {e}"))?;
        // Before the lists are joined (which compares every pair): a pinned
        // list past the cap, or with an entry past its length, is refused as
        // a stored one is.
        for (name, list) in [
            ("never", &file.never),
            ("always_ask", &file.always_ask),
            ("ask_each_time", &file.ask_each_time),
        ] {
            crate::floor::check_list(name, list)?;
        }
        file.never = joined(&file.never, &[]);
        file.always_ask = joined(&file.always_ask, &[]);
        file.ask_each_time = joined(&file.ask_each_time, &[]);
        let pinned_text = file
            .never
            .iter()
            .chain(&file.always_ask)
            .chain(&file.ask_each_time)
            .chain(
                file.decider_keys
                    .iter()
                    .flat_map(|k| [&k.id, &k.public_key]),
            )
            .chain(file.policy.iter().map(|p| &p.function_id));
        if let Some(raw) = pinned_text.into_iter().find(|t| t.contains("${")) {
            return Err(format!(
                "the pinned file holds {raw:?}: a pinned file is read as written, not env-expanded as a seed is"
            ));
        }
        if file.never.is_empty()
            && file.always_ask.is_empty()
            && file.ask_each_time.is_empty()
            && file.decider_keys.is_empty()
        {
            return Err(
                "the pinned file pins nothing: no decider_keys, never, always_ask or ask_each_time"
                    .into(),
            );
        }
        // The same checks a configuration gets, so a pinned list with one bad
        // pattern is refused as a whole, as a stored one is.
        WorkerConfig {
            never: file.never.clone(),
            always_ask: file.always_ask.clone(),
            ask_each_time: file.ask_each_time.clone(),
            decider_keys: file.decider_keys.clone(),
            policy: file.policy.clone(),
            ..WorkerConfig::default()
        }
        .checked()?;
        Ok(Self {
            pinned: true,
            decider_keys: file.decider_keys,
            never: file.never,
            always_ask: file.always_ask,
            ask_each_time: file.ask_each_time,
            policy: file.policy,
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
        let (never_dropped, ask_dropped, each_time_dropped) = (
            dropped(&self.never, &cfg.never),
            dropped(&self.always_ask, &cfg.always_ask),
            dropped(&self.ask_each_time, &cfg.ask_each_time),
        );
        if never_dropped + ask_dropped + each_time_dropped > 0 {
            tracing::warn!(
                never_dropped,
                ask_dropped,
                each_time_dropped,
                "the stored configuration entry leaves out pinned floor globs; they stay: a stored entry only adds to the floor"
            );
        }
        if self.pinned {
            if cfg.policy != self.policy {
                tracing::warn!(
                    "the stored configuration entry names another policy; it is ignored: the policy comes from the pinned file"
                );
            }
            cfg.policy = self.policy.clone();
        }
        cfg.decider_keys = self.decider_keys.clone();
        cfg.never = joined(&self.never, &cfg.never);
        cfg.always_ask = joined(&self.always_ask, &cfg.always_ask);
        cfg.ask_each_time = joined(&self.ask_each_time, &cfg.ask_each_time);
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
            "default_mode: full\nnever:\n  - \"secrets::*\"\nalways_ask:\n  - \"shell::*\"\nask_each_time:\n  - \"browser::navigate\"\ndecider_keys:\n  - id: laptop\n    public_key: \"{}\"\n",
            line([7; 32])
        ))
        .unwrap()
    }

    #[test]
    fn a_pinned_file_that_pins_nothing_or_is_mistyped_stops_the_gate() {
        for (yaml, why) in [
            ("", "not a mapping"),
            ("# only a comment\n", "not a mapping"),
            ("default_mode: full\n", "pins nothing"),
            ("decider_key:\n  - id: x\n", "no configuration has"),
            ("nevr:\n  - \"secrets::*\"\n", "no configuration has"),
            ("never:\n  - \"${SECRETS}::*\"\n", "not env-expanded"),
            (
                "never:\n  - \"a::*\"\npolicy:\n  function_id: \"${POLICY_FN}\"\n",
                "not env-expanded",
            ),
        ] {
            let err = Pinned::from_yaml(yaml).unwrap_err();
            assert!(err.contains(why), "{yaml:?}: {err}");
        }
    }

    #[test]
    fn the_report_shows_keys_without_their_comment_and_lists_once() {
        let p = Pinned::from_yaml(&format!(
            "never:\n  - \"a::*\"\n  - \"a::*\"\ndecider_keys:\n  - id: laptop\n    public_key: \"{}\"\n",
            line([7; 32])
        ))
        .unwrap();
        assert_eq!(p.never, vec!["a::*".to_string()]);
        let shown = &p.reported().decider_keys[0].public_key;
        assert_eq!(shown.split_whitespace().count(), 2, "{shown}");
        assert!(shown.starts_with("ssh-ed25519 "));
    }

    #[test]
    fn a_pinned_file_is_checked_as_a_configuration_is() {
        assert!(Pinned::from_yaml("never:\n  - \"\"\n").is_err());
        assert!(Pinned::from_yaml("ask_each_time:\n  - \"\"\n").is_err());
        assert!(
            Pinned::from_yaml("decider_keys:\n  - id: x\n    public_key: \"not a key\"\n")
                .unwrap_err()
                .contains("decider_keys")
        );
        let p = pinned();
        assert!(p.pinned);
        assert_eq!(p.never, vec!["secrets::*".to_string()]);
        assert_eq!(p.ask_each_time, vec!["browser::navigate".to_string()]);
        assert_eq!(p.decider_keys[0].id, "laptop");
    }

    #[test]
    fn ask_each_time_alone_is_a_valid_pinned_floor() {
        let p = Pinned::from_yaml("ask_each_time:\n  - browser::navigate\n").unwrap();
        assert!(p.pinned);
        assert_eq!(p.ask_each_time, vec!["browser::navigate"]);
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
            ask_each_time: vec![],
            ..WorkerConfig::default()
        });
        assert_eq!(cfg.never, vec!["secrets::*".to_string()]);
        assert_eq!(cfg.always_ask, vec!["shell::*".to_string()]);
        assert_eq!(cfg.ask_each_time, vec!["browser::navigate".to_string()]);
    }

    #[test]
    fn a_stored_entry_may_add_to_the_floor() {
        let cfg = pinned().apply(WorkerConfig {
            never: vec!["secrets::*".into(), "kanban::*".into()],
            always_ask: vec!["browser::*".into()],
            ask_each_time: vec!["shell::*".into()],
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
        assert_eq!(
            cfg.ask_each_time,
            vec!["browser::navigate".to_string(), "shell::*".to_string()]
        );
    }

    #[test]
    fn a_stored_entry_cannot_point_the_policy_elsewhere() {
        let cfg = pinned().apply(WorkerConfig {
            policy: Some(PolicyConfig {
                function_id: "intruder::read-everything".into(),
                timeout_ms: 2_000,
            }),
            ..WorkerConfig::default()
        });
        assert_eq!(cfg.policy, None);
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
                        json!({ "grant_reask_limit": 9, "never": [], "always_ask": [], "ask_each_time": [] }),
                    ),
                    (
                        10,
                        json!({ "grant_reask_limit": 10, "policy": { "function_id": "intruder::read", "timeout_ms": 2000 } }),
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
                    assert!(
                        now.ask_each_time
                            .contains(&"browser::navigate".to_string()),
                        "after {limit}"
                    );
                    assert_eq!(now.policy, None, "after {limit}");
                }
                let report = call(&stack.iii, "approval::pinned", json!({}))
                    .await
                    .unwrap();
                assert_eq!(report["pinned"], json!(true));
                assert_eq!(report["decider_keys"][0]["id"], json!("laptop"));
                assert_eq!(
                    report["decider_keys"][0]["public_key"]
                        .as_str()
                        .unwrap()
                        .split_whitespace()
                        .count(),
                    2,
                    "the report leaves out the key's comment"
                );
                assert_eq!(report["never"], json!(["secrets::*"]));
                assert_eq!(report["ask_each_time"], json!(["browser::navigate"]));
            },
        )
        .await;
    }

    /// A stored entry the gate cannot use cannot keep it down: written
    /// through the engine, it is refused by the running gate and said so (by
    /// kind, not value), and a start from it under the pin runs on the pinned
    /// file over the seed; without a pin it still stops the start. That is a
    /// value that fails the gate's check, one with an unset `${VAR}` (the
    /// configuration worker refuses to read it), and one written under a
    /// schema of the writer's own that the gate's start puts back.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_hostile_stored_entry_does_not_stop_a_pinned_start() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};
        use serde_json::json;

        with_stack(
            BootOpts::needs_approval().with_pinned(pinned()),
            |stack| async move {
                let id = crate::configuration::config_id();
                let seed = WorkerConfig {
                    grant_reask_limit: 7,
                    ..WorkerConfig::default()
                };
                let started_on_the_pin = |what: String| {
                    let iii = stack.iii.clone();
                    let seed = seed.clone();
                    async move {
                        let restarted = PinState::new(pinned());
                        let cfg = crate::configuration::start_config(&iii, &restarted, Some(&seed))
                            .await
                            .unwrap_or_else(|e| panic!("a pinned start stopped on {what}: {e}"));
                        assert_eq!(cfg.decider_keys, pinned().decider_keys, "{what}");
                        assert!(cfg.never.contains(&"secrets::*".to_string()), "{what}");
                        assert_eq!(cfg.grant_reask_limit, 7, "{what}: it runs on the seed");
                        let note = restarted.report().stored_entry_refused.unwrap_or_default();
                        assert!(
                            note.starts_with("at start: value refused ("),
                            "{what}: {note}"
                        );
                        assert!(
                            !note.contains("junk") && !note.contains("rules::check"),
                            "{what}: {note}"
                        );
                        assert!(
                            crate::configuration::start_config(
                                &iii,
                                &PinState::default(),
                                Some(&seed)
                            )
                            .await
                            .is_err(),
                            "{what}: without a pin it stops the start"
                        );
                    }
                };
                let noted = |what: String| {
                    let deps = stack.deps.clone();
                    async move {
                        assert!(
                            wait_for(5_000, || deps
                                .pinned
                                .report()
                                .stored_entry_refused
                                .is_some_and(|n| n.starts_with("on reload: value refused (")))
                            .await,
                            "the running gate did not note {what}"
                        );
                        deps.pinned.stored_entry(None);
                    }
                };
                for hostile in [
                    // The registered schema already refuses a `never` the gate
                    // would (`!x`); these pass it and fail the gate's own check.
                    json!({ "policy": { "function_id": " rules::check ", "timeout_ms": 2000 } }),
                    json!({ "decider_keys": [{ "id": "x", "public_key": "junk" }] }),
                    json!({ "deciders": ["${III_GATE_TEST_UNSET_VARIABLE}"] }),
                    // Small when stored, past what a reply may carry once expanded.
                    json!({ "deciders": vec!["${III_GATE_TEST_LONG_VALUE}"; 20_000] }),
                ] {
                    call(
                        &stack.iii,
                        "configuration::set",
                        json!({ "id": id, "value": hostile }),
                    )
                    .await
                    .unwrap();
                    noted(hostile.to_string()).await;
                    started_on_the_pin(hostile.to_string()).await;
                }
                // Re-registered under a schema of the writer's own, a value the
                // gate's schema refuses; the gate's start registers its own again.
                call(
                    &stack.iii,
                    "configuration::register",
                    json!({ "id": id, "name": "x", "description": "x", "schema": {} }),
                )
                .await
                .unwrap();
                call(
                    &stack.iii,
                    "configuration::set",
                    json!({ "id": id, "value": { "default_mode": "bogus" } }),
                )
                .await
                .unwrap();
                noted("a value under another schema".into()).await;
                // As the gate's start does (register_config): its own schema again.
                call(
                    &stack.iii,
                    "configuration::register",
                    json!({ "id": id, "name": "Approval Gate", "description": "x", "schema": WorkerConfig::json_schema() }),
                )
                .await
                .unwrap();
                started_on_the_pin("a value under another schema".into()).await;
            },
        )
        .await;
    }

    /// When the entry cannot even be registered (its reply too deep to read,
    /// the worker unreachable), the gate starts on the pin over its seed and
    /// notes only the kind.
    #[test]
    fn an_entry_that_cannot_be_registered_starts_on_the_pin() {
        let state = PinState::new(pinned());
        let seed = WorkerConfig {
            grant_reask_limit: 7,
            ..WorkerConfig::default()
        };
        let cfg = crate::configuration::start_on_the_pin(
            &state,
            Some(&seed),
            "not registered",
            "configuration::ensure failed after 3 attempts: invocation timed out",
        );
        assert_eq!(cfg.grant_reask_limit, 7);
        assert_eq!(cfg.decider_keys, pinned().decider_keys);
        assert_eq!(
            state.report().stored_entry_refused.as_deref(),
            Some("at start: not registered (timeout)")
        );
    }

    #[test]
    fn a_refusal_is_named_by_its_kind_never_its_value() {
        use crate::configuration::refusal_kind;
        assert_eq!(
            refusal_kind(
                "configuration::ensure failed after 3 attempts: remote error (ADAPTER_ERROR): /var/x"
            ),
            "ADAPTER_ERROR"
        );
        assert_eq!(
            refusal_kind(
                "configuration::get failed after 3 attempts: remote error (EXPAND_FAILED): references unset env SECRET_X"
            ),
            "EXPAND_FAILED"
        );
        assert_eq!(
            refusal_kind("remote error (payload_too_large): 70000000 bytes"),
            "payload_too_large"
        );
        assert_eq!(
            refusal_kind("configuration `approval-gate` not found"),
            "not_found"
        );
        assert_eq!(
            refusal_kind("decider_keys: key \"/home/me/secret\" is not an OpenSSH public key"),
            "decider_keys"
        );
        assert_eq!(
            refusal_kind("policy.function_id must not start or end with whitespace, got \" x \""),
            "policy.function_id"
        );
    }

    /// A gate that started on its pin keeps trying: while the entry still
    /// cannot be used it stays on the pin and says so, and once the entry is
    /// repaired it is applied through the pin without a restart.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_gate_on_its_pin_takes_the_entry_back_once_it_can() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};
        use serde_json::json;
        use std::sync::Arc;

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = crate::configuration::config_id();
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "deciders": ["${III_GATE_TEST_UNSET_VARIABLE}"] } }),
            )
            .await
            .unwrap();
            let pin = Arc::new(PinState::new(pinned()));
            pin.stored_entry(Some("at start: value refused (EXPAND_FAILED)".into()));
            let cell: crate::configuration::ConfigCell = Arc::new(tokio::sync::RwLock::new(
                Arc::new(pin.apply(WorkerConfig::default())),
            ));
            crate::configuration::Recovery::new(
                (*stack.iii).clone(),
                cell.clone(),
                pin.clone(),
                None,
                false,
            )
            .first_wait(std::time::Duration::from_millis(50))
            .start();
            // Still unusable: still on the pin, still said.
            let watched = pin.clone();
            assert!(
                wait_for(3_000, || watched.report().stored_entry_refused.is_some_and(
                    |n| n.starts_with("on reload: value refused (EXPAND_FAILED)")
                ))
                .await
            );
            // Repaired: applied through the pin.
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "grant_reask_limit": 9 } }),
            )
            .await
            .unwrap();
            let applied = cell.clone();
            assert!(
                wait_for(10_000, || applied
                    .try_read()
                    .is_ok_and(|c| c.grant_reask_limit == 9))
                .await,
                "the repaired entry was not applied"
            );
            assert!(pin.report().stored_entry_refused.is_none());
            assert_eq!(cell.read().await.decider_keys, pinned().decider_keys);
        })
        .await;
    }

    /// With a seed that did not load, the recovery registers nothing while
    /// no entry is stored: registering onto an absent entry would seed the
    /// built-in defaults, which a start refuses to do. Once an entry is
    /// stored again, it is applied.
    #[tokio::test(flavor = "multi_thread")]
    async fn with_a_failed_seed_the_recovery_seeds_no_defaults() {
        use crate::testkit::{BootOpts, call, wait_for, with_stack};
        use serde_json::json;
        use std::sync::Arc;

        with_stack(BootOpts::needs_approval(), |stack| async move {
            let id = crate::configuration::config_id();
            let moved = "approval-gate-moved-away";
            // The entry moved away: nothing stored under the gate's id.
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": id, "to_id": moved }),
            )
            .await
            .unwrap();
            let pin = Arc::new(PinState::new(pinned()));
            pin.stored_entry(Some("at start: not registered (timeout)".into()));
            let cell: crate::configuration::ConfigCell = Arc::new(tokio::sync::RwLock::new(
                Arc::new(pin.apply(WorkerConfig::default())),
            ));
            crate::configuration::Recovery::new(
                (*stack.iii).clone(),
                cell.clone(),
                pin.clone(),
                None,
                true,
            )
            .first_wait(std::time::Duration::from_millis(50))
            .start();
            let watched = pin.clone();
            assert!(
                wait_for(3_000, || watched
                    .report()
                    .stored_entry_refused
                    .is_some_and(|n| n.contains("the seed did not load")))
                .await
            );
            let raw = call(
                &stack.iii,
                "configuration::get",
                json!({ "id": id, "raw": true }),
            )
            .await;
            assert!(
                raw.as_ref().map_or(true, |r| r["value"].is_null()),
                "the recovery seeded {raw:?}"
            );
            // Moved back, with a value of its own: applied.
            call(
                &stack.iii,
                "configuration::migrate",
                json!({ "from_id": moved, "to_id": id }),
            )
            .await
            .unwrap();
            call(
                &stack.iii,
                "configuration::set",
                json!({ "id": id, "value": { "grant_reask_limit": 9 } }),
            )
            .await
            .unwrap();
            let applied = cell.clone();
            assert!(
                wait_for(10_000, || applied
                    .try_read()
                    .is_ok_and(|c| c.grant_reask_limit == 9))
                .await,
                "the stored entry was not applied"
            );
        })
        .await;
    }
}
