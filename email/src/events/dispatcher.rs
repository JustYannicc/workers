//! Turns a normalized `Event` into a call of `email::on-new-mail`. iii
//! delivers the call to every observer whose filters match it; the call does
//! not wait for their targets.

use async_trait::async_trait;
use iii_sdk::{CallAction, CallRequest, IIIClient, Observer};
use std::sync::Arc;
use tokio::sync::watch;

use super::Event;
use super::new_mail::{NewMailEvent, ON_NEW_MAIL_FN};

/// What became of one `email::on-new-mail` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The call was handed to the SDK, which delivers it to the matching
    /// observers.
    Sent,
    /// Nothing observes `email::on-new-mail`: no call was made.
    Unobserved,
    /// This event could not be called: it did not serialize, or the SDK
    /// refused it.
    Failed,
}

#[async_trait]
pub trait EventDispatcher: Send + Sync {
    async fn dispatch(&self, event: Event) -> Delivery;

    /// How many observers of `email::on-new-mail` have become active so
    /// far. A listener holding mail nobody received takes it before it
    /// announces, and announces again once it has moved. `None` when the
    /// dispatcher cannot tell.
    fn observers_added(&self) -> Option<watch::Receiver<u64>> {
        None
    }
}

pub struct EngineDispatcher {
    iii: Arc<IIIClient>,
    added: watch::Sender<u64>,
}

impl EngineDispatcher {
    /// Create it before `email::on-new-mail` is registered, so its hook runs
    /// for every observer.
    pub fn new(iii: Arc<IIIClient>) -> Self {
        let (added, _) = watch::channel(0_u64);
        let count = added.clone();
        iii.on_observer_added_for(ON_NEW_MAIL_FN, move |obs: Observer| {
            let count = count.clone();
            async move {
                // The hook runs before the observer is active: count it once
                // the engine has accepted it, so a call made then reaches it.
                tokio::spawn(async move {
                    if obs.accepted().await.is_ok() {
                        count.send_modify(|n| *n += 1);
                    }
                });
                Ok(())
            }
        });
        Self { iii, added }
    }
}

#[async_trait]
impl EventDispatcher for EngineDispatcher {
    fn observers_added(&self) -> Option<watch::Receiver<u64>> {
        Some(self.added.subscribe())
    }

    async fn dispatch(&self, event: Event) -> Delivery {
        // Held only while nothing observes the function at all: an observer's
        // filters may look at any field (`from`, `subject`), so a message one
        // filter passes over is not held for it.
        if !self.iii.is_observed(ON_NEW_MAIL_FN) {
            return Delivery::Unobserved;
        }
        let (account, folder, uid) = (event.account.clone(), event.folder.clone(), event.uid);
        let payload = match serde_json::to_value(NewMailEvent::from(event)) {
            Ok(payload) => payload,
            Err(e) => {
                tracing::warn!(
                    %account,
                    %folder,
                    uid,
                    error = %e,
                    "email::on-new-mail event did not serialize"
                );
                return Delivery::Failed;
            }
        };
        let request = CallRequest {
            action: Some(CallAction::Void),
            ..CallRequest::new(ON_NEW_MAIL_FN, payload)
        };
        match self.iii.call(request).await {
            Ok(_) => Delivery::Sent,
            Err(e) => {
                tracing::warn!(
                    %account,
                    %folder,
                    uid,
                    error = %e,
                    "email::on-new-mail call failed"
                );
                Delivery::Failed
            }
        }
    }
}
