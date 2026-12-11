//! Which calls record their payloads in the engine's traces.
//!
//! The SDK records a call's input and output on its span unless the
//! function says no. A connection with `trace_payloads: false` says no for
//! every call that names it. Each function names its connection one way
//! ([`Names`]): by `db` (the default connection when a call leaves it out,
//! as `AppState::resolve_db` picks it), by the `transaction_id` of a
//! transaction on it, or by the `handle_id` of a statement prepared on it.
//! A transaction or statement opened while its connection had the setting
//! off keeps its own calls untraced, even after the connection is renamed,
//! removed or traced again. The row-changed events its commit announces
//! name the connection, so they follow its setting at the commit.
//!
//! Until a connection has had the setting off, every call records, as
//! before. From then on a call records only when the connection it names
//! is configured and traced: an unknown connection, transaction or
//! statement, or one that cannot be looked up without waiting, records
//! nothing.

use std::collections::HashSet;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::config::{DEFAULT_DB_NAME, WorkerConfig};
use crate::handle::HandleRegistry;
use crate::transaction::TxRegistry;

/// How a function's input names its connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    /// `db`, or the default connection when it is absent.
    Db,
    /// `transaction_id`, from `beginTransaction`.
    Transaction,
    /// `handle_id`, from `prepareStatement`.
    Handle,
}

#[derive(Default)]
pub struct TracePayloads {
    snapshot: RwLock<Snapshot>,
    /// A connection has had `trace_payloads: false` in this process.
    ever_untraced: AtomicBool,
}

#[derive(Default)]
struct Snapshot {
    /// Configured connections whose calls record.
    traced: HashSet<String>,
    /// Configured connections whose calls record nothing.
    untraced: HashSet<String>,
    /// The connections a call that names none may use; empty when it
    /// cannot be told.
    defaults: Vec<String>,
}

impl Snapshot {
    fn of(cfg: &WorkerConfig) -> Self {
        let untraced: HashSet<String> = cfg
            .databases
            .iter()
            .filter(|(_, db)| !db.trace_payloads)
            .map(|(name, _)| name.clone())
            .chain(cfg.invalid_untraced.iter().cloned())
            .collect();
        let mut names: Vec<&String> = cfg.databases.keys().chain(cfg.invalid.keys()).collect();
        names.sort();
        names.dedup();
        let defaults = match names.as_slice() {
            [only] => vec![(*only).clone()],
            _ if names.iter().any(|name| *name == DEFAULT_DB_NAME) => {
                vec![DEFAULT_DB_NAME.to_string()]
            }
            _ => Vec::new(),
        };
        let traced = names
            .into_iter()
            .filter(|name| !untraced.contains(*name))
            .cloned()
            .collect();
        Self {
            traced,
            untraced,
            defaults,
        }
    }

    /// Whether a call on `db` records.
    fn traces(&self, db: &str) -> bool {
        self.traced.contains(db) && !self.untraced.contains(db)
    }
}

impl TracePayloads {
    /// Takes the connections' settings from `cfg`, once it is applied.
    pub fn update(&self, cfg: &WorkerConfig) {
        self.set(Snapshot::of(cfg));
    }

    /// While `cfg` replaces the configuration: what either the old or the
    /// new configuration keeps out of traces stays out, so a call that
    /// decides from here until the swap and runs after it records nothing
    /// it should not. [`update`](Self::update) follows once the swap is
    /// done.
    pub fn widen(&self, cfg: &WorkerConfig) {
        let next = Snapshot::of(cfg);
        let widened = {
            let current = self.read();
            let mut defaults = current.defaults.clone();
            for db in next.defaults {
                if !defaults.contains(&db) {
                    defaults.push(db);
                }
            }
            Snapshot {
                traced: current.traced.intersection(&next.traced).cloned().collect(),
                untraced: current.untraced.union(&next.untraced).cloned().collect(),
                defaults,
            }
        };
        self.set(widened);
    }

    fn set(&self, snapshot: Snapshot) {
        if !snapshot.untraced.is_empty() {
            self.ever_untraced.store(true, Ordering::Release);
        }
        *self.snapshot.write().unwrap_or_else(|e| e.into_inner()) = snapshot;
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Snapshot> {
        self.snapshot.read().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether calls on connection `db` record their payloads now: what a
    /// new transaction or prepared statement on it keeps.
    pub fn traces(&self, db: &str) -> bool {
        !self.ever_untraced.load(Ordering::Acquire) || self.read().traces(db)
    }

    /// Whether a call with this input, naming its connection as `names`
    /// says, records its payloads.
    pub fn records(
        &self,
        names: Names,
        input: &Value,
        transactions: &TxRegistry,
        handles: &HandleRegistry,
    ) -> bool {
        if !self.ever_untraced.load(Ordering::Acquire) {
            return true;
        }
        let snapshot = self.read();
        let opened = |origin: Option<(String, bool)>| {
            origin.is_some_and(|(db, traced)| traced && snapshot.traces(&db))
        };
        match names {
            Names::Transaction => opened(
                input["transaction_id"]
                    .as_str()
                    .and_then(|id| transactions.origin(id)),
            ),
            Names::Handle => opened(
                input["handle_id"]
                    .as_str()
                    .and_then(|id| handles.origin(id)),
            ),
            Names::Db => match input.get("db") {
                None | Some(Value::Null) => {
                    !snapshot.defaults.is_empty()
                        && snapshot.defaults.iter().all(|db| snapshot.traces(db))
                }
                Some(Value::String(db)) => snapshot.traces(db),
                Some(_) => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TWO: &str = "databases:\n  primary:\n    url: \"sqlite::memory:\"\n  \
                       notes:\n    url: \"sqlite::memory:\"\n    trace_payloads: false\n";

    fn policy(yaml: &str) -> TracePayloads {
        let policy = TracePayloads::default();
        policy.update(&WorkerConfig::from_yaml(yaml).expect("config"));
        policy
    }

    fn records(policy: &TracePayloads, names: Names, input: Value) -> bool {
        policy.records(names, &input, &TxRegistry::new(), &HandleRegistry::new())
    }

    #[test]
    fn every_call_records_by_default() {
        let policy = policy("databases:\n  primary:\n    url: \"sqlite::memory:\"\n");
        for (names, input) in [
            (Names::Db, json!({ "db": "primary", "sql": "SELECT 1" })),
            (Names::Db, json!({ "sql": "SELECT 1" })),
            (Names::Db, json!({ "db": "other" })),
            (Names::Transaction, json!({ "transaction_id": "unknown" })),
            (Names::Handle, json!({ "handle_id": "unknown" })),
        ] {
            assert!(records(&policy, names, input.clone()), "{input}");
        }
        assert!(policy.traces("primary") && policy.traces("other"));
    }

    #[test]
    fn a_connection_with_trace_payloads_false_records_nothing() {
        let policy = policy(TWO);
        assert!(!records(
            &policy,
            Names::Db,
            json!({ "db": "notes", "sql": "SELECT 1" })
        ));
        assert!(records(
            &policy,
            Names::Db,
            json!({ "db": "primary", "sql": "SELECT 1" })
        ));
        // no `db`: the default connection, `primary`
        assert!(records(&policy, Names::Db, json!({ "sql": "SELECT 1" })));
        // what cannot be told records nothing: an unknown connection, a
        // `db` that is no name, an unknown transaction or statement
        assert!(!records(&policy, Names::Db, json!({ "db": "other" })));
        assert!(!records(&policy, Names::Db, json!({ "db": 7 })));
        assert!(!records(
            &policy,
            Names::Transaction,
            json!({ "transaction_id": "x" })
        ));
        assert!(!records(
            &policy,
            Names::Handle,
            json!({ "handle_id": "x" })
        ));
        assert!(!policy.traces("notes") && policy.traces("primary"));
    }

    #[test]
    fn the_sole_connection_is_the_default() {
        let policy = policy(
            "databases:\n  notes:\n    url: \"sqlite::memory:\"\n    trace_payloads: false\n",
        );
        assert!(!records(&policy, Names::Db, json!({ "sql": "SELECT 1" })));
    }

    #[test]
    fn an_invalid_entry_that_turns_tracing_off_still_records_nothing() {
        let cfg = WorkerConfig::from_json_isolating(&json!({
            "databases": {
                "primary": { "url": "sqlite::memory:" },
                "notes": { "url": "nope://", "trace_payloads": false },
                "broken": { "url": "sqlite::memory:", "trace_payloads": "no" },
            }
        }))
        .expect("isolating");
        assert!(cfg.invalid.contains_key("notes") && cfg.invalid.contains_key("broken"));
        let policy = TracePayloads::default();
        policy.update(&cfg);
        assert!(!records(&policy, Names::Db, json!({ "db": "notes" })));
        assert!(!records(&policy, Names::Db, json!({ "db": "broken" })));
        assert!(records(&policy, Names::Db, json!({ "db": "primary" })));
    }

    /// A reload applies the new setting; an unknown connection still records
    /// nothing once one has had it off.
    #[test]
    fn a_reload_applies_the_new_setting() {
        let policy = policy(TWO);
        assert!(!records(&policy, Names::Db, json!({ "db": "notes" })));
        policy.update(
            &WorkerConfig::from_yaml(
                "databases:\n  primary:\n    url: \"sqlite::memory:\"\n  \
                 notes:\n    url: \"sqlite::memory:\"\n",
            )
            .unwrap(),
        );
        assert!(records(&policy, Names::Db, json!({ "db": "notes" })));
        assert!(!records(&policy, Names::Db, json!({ "db": "other" })));
    }

    /// While a configuration replaces another, what either keeps out of
    /// traces stays out, the default connections of both included.
    #[test]
    fn a_widened_snapshot_keeps_out_what_either_configuration_does() {
        let policy = policy(TWO);
        let next = WorkerConfig::from_yaml(
            "databases:\n  diary:\n    url: \"sqlite::memory:\"\n    trace_payloads: false\n  \
             notes:\n    url: \"sqlite::memory:\"\n",
        )
        .unwrap();
        policy.widen(&next);
        for db in ["notes", "diary"] {
            assert!(!records(&policy, Names::Db, json!({ "db": db })), "{db}");
        }
        // only what both configure and trace records: `primary` is leaving
        assert!(!records(&policy, Names::Db, json!({ "db": "primary" })));
        // the old default is `primary`, the new one none: a call without `db`
        // records nothing while either could serve it
        assert!(!records(&policy, Names::Db, json!({ "sql": "SELECT 1" })));
        policy.update(&next);
        assert!(records(&policy, Names::Db, json!({ "db": "notes" })));
        assert!(!records(&policy, Names::Db, json!({ "db": "diary" })));
    }

    /// The setting is stored only when off, is in the configuration's JSON
    /// Schema, and turning it off keeps the connection's pool.
    #[test]
    fn the_setting_is_stored_described_and_leaves_the_pool_alone() {
        let cfg = WorkerConfig::from_yaml(TWO).unwrap();
        let stored = cfg.to_json();
        assert_eq!(stored["databases"]["notes"]["trace_payloads"], json!(false));
        assert!(
            stored["databases"]["primary"]
                .get("trace_payloads")
                .is_none()
        );
        let reread = WorkerConfig::from_json_isolating(&stored).unwrap();
        assert!(!reread.databases["notes"].trace_payloads);
        assert!(reread.databases["primary"].trace_payloads);

        let schema = WorkerConfig::json_schema().to_string();
        assert!(schema.contains("\"trace_payloads\""), "{schema}");

        let on = &cfg.databases["primary"];
        let material = crate::connector::Material::resolve(on, |_| None).unwrap();
        let off = crate::config::DatabaseConfig {
            trace_payloads: false,
            ..on.clone()
        };
        assert_eq!(
            crate::connector::fingerprint(on, &material),
            crate::connector::fingerprint(&off, &material)
        );
    }

    /// Through a running worker's state: a transaction or prepared statement
    /// follows the connection it was opened on, also after that connection
    /// is removed or traced again; a function decides by the one key it
    /// reads, whatever else the input carries; and the transaction's log
    /// lines leave its SQL out with its payloads.
    #[tokio::test(flavor = "multi_thread")]
    async fn transactions_and_statements_follow_their_connection() {
        use crate::handlers::{AppState, begin_transaction, prepare};
        let cfg = WorkerConfig::from_yaml(TWO).unwrap();
        let st = AppState {
            pools: Default::default(),
            config: std::sync::Arc::new(tokio::sync::RwLock::new(cfg.clone())),
            handles: std::sync::Arc::new(HandleRegistry::new()),
            transactions: TxRegistry::new(),
            log: iii_helpers::observability::Logger::new(),
            row_changes: None,
            runtime: Default::default(),
        };
        let apply = |yaml: &str| {
            let st = st.clone();
            let cfg = WorkerConfig::from_yaml(yaml).unwrap();
            async move {
                crate::configuration::apply_config(&st, cfg, None)
                    .await
                    .unwrap()
            }
        };
        apply(TWO).await;
        let by_db = st.trace_payloads(Names::Db);
        let by_tx = st.trace_payloads(Names::Transaction);
        let by_handle = st.trace_payloads(Names::Handle);

        let begin = |db: &str| {
            let st = st.clone();
            let req = serde_json::from_value(json!({ "db": db })).unwrap();
            async move { begin_transaction::handle(&st, req).await.unwrap() }
        };
        let notes_tx = begin("notes").await.transaction.id;
        let primary_tx = begin("primary").await.transaction.id;
        assert!(!by_tx(
            &json!({ "transaction_id": notes_tx, "sql": "SELECT 1" })
        ));
        assert!(by_tx(
            &json!({ "transaction_id": primary_tx, "sql": "SELECT 1" })
        ));
        assert!(!st.logs_statement_of(&notes_tx));
        assert!(st.logs_statement_of(&primary_tx));

        let prepare = |db: &str| {
            let st = st.clone();
            let req = serde_json::from_value(json!({ "db": db, "sql": "SELECT ?" })).unwrap();
            async move { prepare::handle(&st, req).await.unwrap() }
        };
        let notes_handle = prepare("notes").await.handle.id;
        let primary_handle = prepare("primary").await.handle.id;
        assert!(!by_handle(
            &json!({ "handle_id": notes_handle, "params": [1] })
        ));
        assert!(by_handle(
            &json!({ "handle_id": primary_handle, "params": [1] })
        ));

        // a stray key does not choose the connection: `query` runs on `db`
        assert!(!by_db(
            &json!({ "db": "notes", "transaction_id": primary_tx, "sql": "SELECT 1" })
        ));
        assert!(!by_db(
            &json!({ "db": "notes", "handle_id": primary_handle })
        ));
        // a row-changed event names its connection as `db`
        assert!(!by_db(
            &json!({ "db": "notes", "table": "t", "op": "INSERT" })
        ));

        // `notes` removed: its transaction, statement and events still
        // record nothing
        apply("databases:\n  primary:\n    url: \"sqlite::memory:\"\n").await;
        assert!(!by_tx(&json!({ "transaction_id": notes_tx })));
        assert!(!by_handle(&json!({ "handle_id": notes_handle })));
        assert!(!by_db(
            &json!({ "db": "notes", "table": "t", "op": "INSERT" })
        ));
        assert!(by_tx(&json!({ "transaction_id": primary_tx })));

        // `notes` back, traced: new calls on it record, the transaction
        // opened while it was not still does not
        apply(
            "databases:\n  primary:\n    url: \"sqlite::memory:\"\n  \
             notes:\n    url: \"sqlite::memory:\"\n",
        )
        .await;
        assert!(by_db(&json!({ "db": "notes", "sql": "SELECT 1" })));
        assert!(!by_tx(&json!({ "transaction_id": notes_tx })));
        let traced_tx = begin("notes").await.transaction.id;
        assert!(by_tx(&json!({ "transaction_id": traced_tx })));
    }
}
