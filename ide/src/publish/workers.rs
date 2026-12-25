//! The calls to other workers, behind a seam so tests run without an engine.

use std::time::Duration;

use async_trait::async_trait;
use iii_sdk::IIIClient;
use iii_sdk::errors::Error;
use iii_sdk::protocol::CallRequest;
use serde_json::Value;

#[async_trait]
pub trait Workers: Send + Sync {
    async fn call(&self, function: &str, payload: Value, timeout: Duration)
    -> Result<Value, Error>;
}

#[async_trait]
impl Workers for IIIClient {
    async fn call(
        &self,
        function: &str,
        payload: Value,
        timeout: Duration,
    ) -> Result<Value, Error> {
        let request = CallRequest {
            function_id: function.to_string(),
            payload,
            action: None,
            timeout_ms: Some(timeout.as_millis() as u64),
        };
        IIIClient::call(self, request).await
    }
}

/// Whether the worker of a function doesn't run here.
pub(super) fn is_missing(error: &Error) -> bool {
    matches!(error, Error::Remote { code, .. } if code == "function_not_found")
}

/// An error's own words.
pub(super) fn words(error: &Error) -> String {
    match error {
        Error::Remote { message, .. } | Error::Handler(message) => message.clone(),
        other => other.to_string(),
    }
}
