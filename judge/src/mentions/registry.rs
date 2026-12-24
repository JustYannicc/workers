//! The installed mention providers: functions whose registration metadata
//! carries a `mention` descriptor (`crates/mention-contract`). Listed with
//! `include_internal: true` (mention functions are internal), which is the
//! engine's whole registry, and kept: every agent step consults it, and a turn
//! waits for the answer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use iii_sdk::{CallRequest, IIIClient};
use mention_contract::MentionProvider;
use serde_json::{Value, json};

const FUNCTIONS_LIST_ID: &str = "engine::functions::list";
const LIST_TIMEOUT_MS: u64 = 3_000;
const CACHE_TTL: Duration = Duration::from_secs(15);

/// A provider and the get function that declared it.
#[derive(Debug, Clone, PartialEq)]
pub struct Provider {
    pub get_function_id: String,
    pub descriptor: MentionProvider,
}

/// Providers out of an `engine::functions::list` answer, sorted by name.
/// A name claimed by two functions goes to the lexicographically first
/// function id — the console resolves the same way.
pub fn parse_providers(response: &Value) -> Vec<Provider> {
    let mut by_name: BTreeMap<String, Provider> = BTreeMap::new();
    let Some(rows) = response.get("functions").and_then(Value::as_array) else {
        return Vec::new();
    };
    for row in rows {
        let Some(function_id) = row.get("function_id").and_then(Value::as_str) else {
            continue;
        };
        let Some(descriptor) = row.get("metadata").and_then(MentionProvider::from_metadata) else {
            continue;
        };
        let candidate = Provider {
            get_function_id: function_id.to_string(),
            descriptor,
        };
        match by_name.get(&candidate.descriptor.name) {
            Some(existing) if existing.get_function_id <= candidate.get_function_id => {}
            _ => {
                by_name.insert(candidate.descriptor.name.clone(), candidate);
            }
        }
    }
    by_name.into_values().collect()
}

#[derive(Default)]
struct Cached {
    /// The last try, also one that failed.
    at: Option<Instant>,
    /// The last list there was.
    providers: Option<Vec<Provider>>,
}

/// The provider list, asked for at most every `CACHE_TTL`. A failed try keeps
/// the last good list.
#[derive(Clone, Default)]
pub struct ProviderRegistry {
    cached: Arc<Mutex<Cached>>,
    renewing: Arc<tokio::sync::Mutex<()>>,
}

impl ProviderRegistry {
    /// The last list, at once: one older than `CACHE_TTL` is renewed in the
    /// background, for the next step. Only the first use waits.
    pub async fn providers(&self, iii: &IIIClient) -> Vec<Provider> {
        self.last(ask(iii.clone())).await
    }

    /// The list as it was at most `CACHE_TTL` ago, waited for.
    pub async fn current(&self, iii: &IIIClient) -> Vec<Provider> {
        self.renew(ask(iii.clone())).await;
        self.known()
    }

    async fn last(
        &self,
        ask: impl Future<Output = Option<Vec<Provider>>> + Send + 'static,
    ) -> Vec<Provider> {
        let (listed, fresh) = {
            let cached = self.cached();
            (cached.providers.is_some(), is_fresh(&cached))
        };
        if !listed {
            self.renew(ask).await;
        } else if !fresh {
            let registry = self.clone();
            tokio::spawn(async move { registry.renew(ask).await });
        }
        self.known()
    }

    /// One at a time: whoever waited for another's try takes its list.
    async fn renew(&self, ask: impl Future<Output = Option<Vec<Provider>>>) {
        let _one = self.renewing.lock().await;
        if is_fresh(&self.cached()) {
            return;
        }
        let answer = ask.await;
        let mut cached = self.cached();
        cached.at = Some(Instant::now());
        if answer.is_some() {
            cached.providers = answer;
        }
    }

    fn known(&self) -> Vec<Provider> {
        self.cached().providers.clone().unwrap_or_default()
    }

    fn cached(&self) -> MutexGuard<'_, Cached> {
        self.cached.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn is_fresh(cached: &Cached) -> bool {
    cached.at.is_some_and(|at| at.elapsed() < CACHE_TTL)
}

async fn ask(iii: IIIClient) -> Option<Vec<Provider>> {
    let answer = iii
        .call(CallRequest {
            function_id: FUNCTIONS_LIST_ID.into(),
            payload: json!({ "include_internal": true }),
            action: None,
            timeout_ms: Some(LIST_TIMEOUT_MS),
        })
        .await;
    match answer {
        Ok(response) => Some(parse_providers(&response)),
        Err(error) => {
            tracing::debug!(%error, "mention providers could not be listed; keeping the last list");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Vec<Provider> {
        let get = format!("{name}::get");
        let metadata = MentionProvider::new(name, name, format!("{name}::search")).metadata();
        parse_providers(&json!({ "functions": [{ "function_id": get, "metadata": metadata }] }))
    }

    fn ids(providers: &[Provider]) -> Vec<&str> {
        providers
            .iter()
            .map(|p| p.get_function_id.as_str())
            .collect()
    }

    fn grown_old(registry: &ProviderRegistry) {
        registry.cached().at = Instant::now().checked_sub(CACHE_TTL);
    }

    // Prevents: every turn waiting for the engine's whole function list, once
    // the last one is a few seconds old.
    #[tokio::test]
    async fn an_old_list_is_used_at_once_and_renewed_meanwhile() {
        let registry = ProviderRegistry::default();
        assert_eq!(
            ids(&registry.last(async { Some(named("kanban")) }).await),
            ["kanban::get"]
        );
        grown_old(&registry);

        let (answer, asked) = tokio::sync::oneshot::channel();
        let slow = async move { asked.await.ok() };
        assert_eq!(ids(&registry.last(slow).await), ["kanban::get"]);

        answer.send(named("trace")).unwrap();
        while ids(&registry.known()) != ["trace::get"] {
            tokio::task::yield_now().await;
        }
        // A fresh one is not asked for again.
        let unasked = async { unreachable!("the list is fresh") };
        assert_eq!(ids(&registry.last(unasked).await), ["trace::get"]);
    }

    #[tokio::test]
    async fn a_failed_try_keeps_the_last_list_and_is_not_made_at_every_step() {
        let registry = ProviderRegistry::default();
        // Nothing to go on with, and still no step waits for the next try.
        assert!(registry.last(async { None }).await.is_empty());
        let unasked = async { unreachable!("it was just tried") };
        assert!(registry.last(unasked).await.is_empty());

        grown_old(&registry);
        registry.renew(async { Some(named("kanban")) }).await;
        grown_old(&registry);
        registry.renew(async { None }).await;
        assert_eq!(ids(&registry.known()), ["kanban::get"]);
    }
}
