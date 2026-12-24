//! Asks every provider for its models again while the router runs. A provider
//! asks its vendor when it starts, when its key changes and when somebody
//! presses refresh; without this, a model or an effort level added meanwhile
//! showed only after one of those.
use std::collections::HashSet;
use std::time::{Duration, Instant};

use futures::future::join_all;
use iii_sdk::{CallRequest, IIIClient};
use serde_json::json;

use crate::config::state::snapshot;
use crate::register::RouterRefs;
use crate::registry::refresh::Refresh;
use crate::registry::store::ProviderRecord;

/// How soon a changed setting is seen, and how soon a provider is asked again
/// that just lost all its models: a vendor's front door may refuse one request
/// (403) that has nothing to do with the key.
const TICK: Duration = Duration::from_secs(60);
/// One slow provider must not hold up the next round.
const TIMEOUT_MS: u64 = 60_000;

/// Whether `provider` has a list to ask for now.
fn asks(provider: &ProviderRecord) -> bool {
    provider.available && provider.declaration.supports_model_listing == Some(true)
}

/// Keep the router's providers current for the life of the process.
pub fn spawn(iii: IIIClient, router: &RouterRefs) {
    let (registry, catalog, config) = (
        router.registry.clone(),
        router.catalog.clone(),
        router.config.clone(),
    );
    tokio::spawn(async move {
        // Its id where it had models and has none now.
        let ask = |id: String| {
            let (catalog, iii) = (&catalog, &iii);
            async move {
                let had = !catalog.slice(&id).await.is_empty();
                let request = CallRequest {
                    function_id: Refresh::Models.function_id(&id),
                    payload: json!({}),
                    action: None,
                    timeout_ms: Some(TIMEOUT_MS),
                };
                // One that cannot be reached keeps the list it has.
                if let Err(error) = iii.call(request).await {
                    tracing::debug!(provider = %id, %error, "the provider's models were not refreshed");
                }
                (had && catalog.slice(&id).await.is_empty()).then_some(id)
            }
        };
        let mut asked = Instant::now();
        let mut lost: HashSet<String> = HashSet::new();
        loop {
            let every = snapshot(&config).settings().models_refresh_s;
            let every = (every > 0).then(|| Duration::from_secs(every));
            tokio::time::sleep(every.unwrap_or(TICK).min(TICK)).await;
            let due = every.is_some_and(|every| asked.elapsed() >= every);
            if !due && lost.is_empty() {
                continue;
            }
            let providers = registry.list().await.into_iter().filter(asks);
            let ids = providers.map(|provider| provider.declaration.id);
            let ids: Vec<String> = ids.filter(|id| due || lost.contains(id)).collect();
            if due {
                asked = Instant::now();
            }
            let gone = join_all(ids.into_iter().map(ask)).await;
            lost = gone.into_iter().flatten().collect();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn only_a_running_provider_with_a_list_is_asked() {
        let record = |available: bool, listing: Value| -> ProviderRecord {
            serde_json::from_value(json!({
                "declaration": { "id": "p", "supports_model_listing": listing },
                "token_hash": "", "worker_id": null, "available": available, "registered_at": 0,
            }))
            .unwrap()
        };
        assert!(asks(&record(true, json!(true))));
        assert!(!asks(&record(false, json!(true))));
        assert!(!asks(&record(true, json!(false))));
        assert!(!asks(&record(true, json!(null))));
    }
}
