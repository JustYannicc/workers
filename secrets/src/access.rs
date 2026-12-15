//! Who may resolve a value, and who may change one.
//!
//! The engine overwrites `_caller_worker_id` on every invocation with the id
//! of the connection that made it, so a caller cannot claim another worker's
//! identity. That id maps to a worker name through `engine::workers::list`
//! (cached; refreshed on a miss, since a new connection means a new id). A
//! caller registered in another namespace than this worker never matches: a
//! second Compose project on the same engine with its own `llm-router` does
//! not get this project's keys.
use std::collections::HashMap;
use std::sync::Arc;

use iii_sdk::{CallRequest, IIIClient};
use serde_json::{Value, json};
use tokio::sync::RwLock;

use crate::config::default_managers;
use crate::error::{SecretsError, codes};

const WORKERS_LIST: &str = "engine::workers::list";
const LOOKUP_TIMEOUT_MS: u64 = 5_000;
/// The engine's namespace for workers that declare none.
pub const DEFAULT_NAMESPACE: &str = "default";

/// The authorization rule, nothing else: an empty allowlist admits nobody,
/// an unidentified caller is never admitted, names match exactly.
pub fn is_authorized(consumers: &[String], caller: Option<&str>) -> bool {
    match caller {
        Some(caller) if !caller.is_empty() => consumers.iter().any(|consumer| consumer == caller),
        _ => false,
    }
}

/// What `managers` may hold besides worker names: a connection the engine
/// stamps an id for but does not list as a worker. The Console's page is
/// one: it calls through ADE's proxy with the browser SDK, which registers
/// no worker name (iii 0.27).
pub const UNLISTED: &str = "(unlisted)";

/// Whether `name` matches a `managers` entry: exactly, or with `*` standing
/// for any run of characters (`iii-cli:*` for the CLI's connections).
pub fn name_matches(pattern: &str, name: &str) -> bool {
    if !pattern.contains('*') {
        return pattern == name;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if name.len() < first.len() + last.len() || !name.starts_with(first) || !name.ends_with(last) {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

/// Who called, as far as the engine says: a worker by its name, a
/// connection it stamped but lists as no worker, or neither (no id, or a
/// worker of another namespace).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    Named(String),
    Unlisted,
    Unknown,
}

impl Caller {
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            _ => None,
        }
    }
}

/// Whether `caller` is a secret's only consumer: a worker that is not a
/// manager may delete such a secret, and no other.
pub fn sole_consumer(consumers: &[String], caller: Option<&str>) -> bool {
    consumers.len() == 1 && is_authorized(consumers, caller)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerIdentity {
    pub name: String,
    /// `None` when the engine does not report one.
    pub namespace: Option<String>,
}

/// `{workers: [{id, name, namespace?}]}` as an id → identity map. Entries
/// without an id or a name are skipped.
pub fn parse_workers(list: &Value) -> HashMap<String, WorkerIdentity> {
    list.get("workers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|worker| {
            let id = worker.get("id")?.as_str()?;
            // Preserve the registered name for exact comparisons. A padded
            // name must never inherit another worker's access.
            let name = worker.get("name")?.as_str()?;
            if id.is_empty() || name.trim().is_empty() {
                return None;
            }
            let namespace = worker
                .get("namespace")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Some((
                id.to_owned(),
                WorkerIdentity {
                    name: name.to_owned(),
                    namespace,
                },
            ))
        })
        .collect()
}

/// The name a caller is authorized as: its worker name, provided it lives in
/// `own_namespace` (an engine that reports no namespace is trusted as-is).
pub fn authorized_name<'a>(identity: &'a WorkerIdentity, own_namespace: &str) -> Option<&'a str> {
    match identity.namespace.as_deref() {
        Some(namespace) if namespace != own_namespace => None,
        _ => Some(identity.name.as_str()),
    }
}

/// id → identity cache over `engine::workers::list`, and the configured
/// managers: the workers that may change any secret.
pub struct CallerDirectory {
    iii: Arc<IIIClient>,
    own_namespace: String,
    cache: RwLock<HashMap<String, WorkerIdentity>>,
    managers: std::sync::RwLock<Vec<String>>,
}

impl CallerDirectory {
    pub fn new(iii: Arc<IIIClient>) -> Self {
        let own_namespace = iii
            .namespace()
            .filter(|namespace| !namespace.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_NAMESPACE.to_owned());
        Self {
            iii,
            own_namespace,
            cache: RwLock::new(HashMap::new()),
            managers: std::sync::RwLock::new(default_managers()),
        }
    }

    /// Replace the managers with the configuration's list.
    pub fn set_managers(&self, managers: Vec<String>) {
        *self.managers.write().unwrap_or_else(|p| p.into_inner()) = managers;
    }

    /// Whether `caller` (a worker name, `None` when unidentified) is a manager.
    pub fn is_manager(&self, caller: Option<&str>) -> bool {
        match caller {
            Some(name) if !name.is_empty() => self.manages(&Caller::Named(name.to_owned())),
            _ => false,
        }
    }

    /// Whether `caller` is a manager: a worker whose name a `managers` entry
    /// matches, or an unlisted connection when `managers` holds [`UNLISTED`].
    pub fn manages(&self, caller: &Caller) -> bool {
        let managers = self.managers.read().unwrap_or_else(|p| p.into_inner());
        match caller {
            Caller::Named(name) => managers
                .iter()
                .any(|entry| entry != UNLISTED && name_matches(entry, name)),
            Caller::Unlisted => managers.iter().any(|entry| entry == UNLISTED),
            Caller::Unknown => false,
        }
    }

    /// The caller's worker name for authorization, `None` when the engine
    /// stamped no id, the id is not a connected worker, or it belongs to
    /// another namespace.
    pub async fn name_of(
        &self,
        caller_worker_id: Option<&str>,
    ) -> Result<Option<String>, SecretsError> {
        Ok(self
            .identify(caller_worker_id)
            .await?
            .name()
            .map(str::to_owned))
    }

    /// Who called: see [`Caller`]. An id that is no listed worker is
    /// [`Caller::Unlisted`] only after a fresh listing, never from the cache.
    pub async fn identify(&self, caller_worker_id: Option<&str>) -> Result<Caller, SecretsError> {
        let Some(id) = caller_worker_id.map(str::trim).filter(|id| !id.is_empty()) else {
            return Ok(Caller::Unknown);
        };
        let named = |identity: &WorkerIdentity| match authorized_name(identity, &self.own_namespace)
        {
            Some(name) => Caller::Named(name.to_owned()),
            None => Caller::Unknown,
        };
        if let Some(identity) = self.cache.read().await.get(id) {
            return Ok(named(identity));
        }
        let list = self
            .iii
            .call(CallRequest {
                function_id: WORKERS_LIST.to_owned(),
                payload: json!({}),
                action: None,
                timeout_ms: Some(LOOKUP_TIMEOUT_MS),
            })
            .await
            .map_err(|_| {
                SecretsError::new(
                    codes::CALLER_LOOKUP_FAILED,
                    "could not identify the calling worker (engine::workers::list failed)",
                )
            })?;
        // Replacing (not merging) the map also forgets disconnected workers.
        let workers = parse_workers(&list);
        let caller = workers.get(id).map_or(Caller::Unlisted, named);
        *self.cache.write().await = workers;
        Ok(caller)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn empty_consumers_admit_nobody() {
        assert!(!is_authorized(&[], Some("llm-router")));
        assert!(!is_authorized(&[], None));
    }

    #[test]
    fn only_listed_identified_callers_are_admitted() {
        let consumers = names(&["llm-router", "judge-typesafe"]);
        assert!(is_authorized(&consumers, Some("llm-router")));
        assert!(is_authorized(&consumers, Some("judge-typesafe")));
        assert!(!is_authorized(&consumers, Some("harness")));
        assert!(!is_authorized(&consumers, Some("LLM-ROUTER")));
        assert!(!is_authorized(&consumers, Some("llm-router ")));
        assert!(!is_authorized(&consumers, Some("")));
        assert!(!is_authorized(&consumers, None));
    }

    #[test]
    fn only_the_sole_consumer_owns_a_secret() {
        assert!(sole_consumer(&names(&["llm-router"]), Some("llm-router")));
        assert!(!sole_consumer(
            &names(&["llm-router", "judge"]),
            Some("judge")
        ));
        assert!(!sole_consumer(&names(&["llm-router"]), Some("judge")));
        assert!(!sole_consumer(&names(&["llm-router"]), None));
        assert!(!sole_consumer(&[], Some("llm-router")));
    }

    #[test]
    fn manager_entries_match_names_exactly_or_by_pattern() {
        for (pattern, name, matches) in [
            ("ade", "ade", true),
            ("ade", "ade2", false),
            ("iii-cli:*", "iii-cli:call", true),
            ("iii-cli:*", "iii-cli:", true),
            ("iii-cli:*", "iii-cli", false),
            ("iii-cli:*", "xiii-cli:call", false),
            ("*:call", "iii-cli:call", true),
            ("a*b*c", "abc", true),
            ("a*b*c", "axxbyyc", true),
            ("a*b*c", "acb", false),
            ("*", "anything", true),
            (UNLISTED, "(unlisted)", true),
        ] {
            assert_eq!(name_matches(pattern, name), matches, "{pattern} ~ {name}");
        }
    }

    #[tokio::test]
    async fn an_unlisted_connection_manages_only_when_managers_say_so() {
        let directory = CallerDirectory::new(Arc::new(IIIClient::new("ws://127.0.0.1:9")));
        assert!(directory.manages(&Caller::Named("ade".into())));
        assert!(!directory.manages(&Caller::Unlisted));
        assert!(!directory.manages(&Caller::Unknown));
        directory.set_managers(names(&["ade", UNLISTED, "iii-cli:*", "connect"]));
        assert!(directory.manages(&Caller::Unlisted));
        assert!(directory.manages(&Caller::Named("iii-cli:call".into())));
        assert!(directory.manages(&Caller::Named("connect".into())));
        // The entry names no worker: a worker that calls itself that is not a manager.
        assert!(!directory.manages(&Caller::Named(UNLISTED.into())));
        assert!(!directory.manages(&Caller::Named("todoist".into())));
        assert!(!directory.manages(&Caller::Unknown));
        assert!(directory.is_manager(Some("iii-cli:call")));
        assert!(!directory.is_manager(None));
    }

    #[test]
    fn workers_list_maps_ids_to_names() {
        let list = json!({"workers":[
            {"id":"a1","name":"llm-router","namespace":"default"},
            {"id":"b2","name":"llm-router","namespace":"other-project"},
            {"id":"c3","name":"ade"},
            {"id":"d4"},
            {"id":"e5","name":"llm-router "},
            {"name":"orphan"}
        ]});
        let workers = parse_workers(&list);
        assert_eq!(workers.len(), 4);
        assert_ne!(
            authorized_name(&workers["e5"], "default"),
            Some("llm-router")
        );
        assert_eq!(
            authorized_name(&workers["a1"], "default"),
            Some("llm-router")
        );
        // Same name, other namespace: not this project's router.
        assert_eq!(authorized_name(&workers["b2"], "default"), None);
        assert_eq!(
            authorized_name(&workers["b2"], "other-project"),
            Some("llm-router")
        );
        // No namespace reported: trusted as-is.
        assert_eq!(authorized_name(&workers["c3"], "default"), Some("ade"));
        assert!(parse_workers(&json!({})).is_empty());
    }
}
