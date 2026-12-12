//! The optional one-line summary of a held call. A function that registers
//! engine metadata `approval_describe: "<function id>"` names a function the
//! gate calls with `{ arguments }` when it holds a call to it. The describer
//! must share the held function's prefix (`pay::describe` for `pay::send`):
//! the gate calls it as itself, with the whole arguments, so a function may
//! not point it at another worker's function. The reply's
//! `summary` string, made one clean line and clipped like a policy reason,
//! goes on the pending record. Anything else (no metadata, a failure, a
//! reply without a string `summary`, no answer in time) means no summary:
//! a summary is never a reason to deny.

use std::sync::Arc;
use std::time::Duration;

use iii_sdk::{CallRequest, CallRequestWithMetadata, IIIClient};
use serde_json::{Value, json};

/// The engine metadata key naming a function's describer.
pub const DESCRIBE_METADATA_KEY: &str = "approval_describe";

/// The longest the gate waits for a summary.
pub const DESCRIBE_BUDGET: Duration = Duration::from_millis(500);

/// The summary of a call to `function_id` (in `namespace`, when the call
/// names one) with `arguments`, within `budget`. The lookup and the
/// describer's call run detached, as the policy call does, so they end at
/// their own deadline after the gate stops waiting.
pub async fn summary(
    iii: &Arc<IIIClient>,
    function_id: &str,
    namespace: Option<&str>,
    arguments: &Value,
    budget: Duration,
) -> Option<String> {
    if budget.is_zero() {
        return None;
    }
    let iii = Arc::clone(iii);
    let function_id = function_id.to_string();
    let namespace = namespace.map(str::to_string);
    let arguments = arguments.clone();
    let timeout_ms = u64::try_from(budget.as_millis()).unwrap_or(u64::MAX).max(1);
    let asked = crate::policy::detached(async move {
        let mut info = json!({ "function_id": function_id });
        if let Some(ns) = &namespace {
            info["namespace"] = json!(ns);
        }
        let row = call(&iii, "engine::functions::info", info, None, timeout_ms).await?;
        let Some(describer) = describer_of(&row).filter(|d| may_describe(&function_id, d)) else {
            return Ok(Value::Null);
        };
        call(
            &iii,
            &describer,
            json!({ "arguments": arguments }),
            namespace.as_deref(),
            timeout_ms,
        )
        .await
    });
    let reply = match tokio::time::timeout(budget, asked).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(error)) => {
            tracing::debug!(error, "no summary for the held call");
            return None;
        }
        Err(_) => {
            tracing::debug!("no summary for the held call within its budget");
            return None;
        }
    };
    reply
        .get("summary")
        .and_then(Value::as_str)
        .and_then(crate::policy::model_text)
}

/// Whether `describer` may describe `function_id`: another function under
/// the same `<prefix>::`. Naming the held function itself would run the call
/// before anyone decided.
fn may_describe(function_id: &str, describer: &str) -> bool {
    describer != function_id && same_prefix(function_id, describer)
}

/// Whether `describer` sits under the same `<prefix>::` as `function_id`.
fn same_prefix(function_id: &str, describer: &str) -> bool {
    match (function_id.split_once("::"), describer.split_once("::")) {
        (Some((own, _)), Some((theirs, rest))) => {
            !own.is_empty() && own == theirs && !rest.is_empty()
        }
        _ => false,
    }
}

/// The describer a function's `engine::functions::info` row names, if any.
fn describer_of(row: &Value) -> Option<String> {
    row.get("metadata")?
        .get(DESCRIBE_METADATA_KEY)?
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

async fn call(
    iii: &IIIClient,
    function_id: &str,
    payload: Value,
    namespace: Option<&str>,
    timeout_ms: u64,
) -> Result<Value, String> {
    let mut request = CallRequestWithMetadata::from(CallRequest {
        function_id: function_id.to_string(),
        payload,
        action: None,
        timeout_ms: Some(timeout_ms),
    });
    if let Some(ns) = namespace {
        request = request.namespace(ns);
    }
    iii.call(request)
        .await
        .map_err(|e| crate::policy::error_kind(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_describer_must_share_the_function_s_prefix() {
        assert!(same_prefix("pay::send", "pay::describe"));
        assert!(same_prefix("pay::send", "pay::v2::describe"));
        assert!(!same_prefix("pay::send", "mail::describe"));
        assert!(!same_prefix("pay::send", "pay::"));
        assert!(!same_prefix("pay::send", "payments::describe"));
        assert!(!same_prefix("send", "send::x"));
        assert!(!same_prefix("::send", "::x"));
    }

    #[test]
    fn a_function_never_describes_itself() {
        assert!(may_describe("pay::send", "pay::describe"));
        assert!(!may_describe("pay::send", "pay::send"));
        assert!(!may_describe("pay::send", "mail::describe"));
    }

    #[test]
    fn the_describer_is_a_non_empty_string_in_metadata() {
        assert_eq!(
            describer_of(&json!({ "metadata": { "approval_describe": "pay::describe" } })),
            Some("pay::describe".to_string())
        );
        for row in [
            json!({}),
            json!({ "metadata": null }),
            json!({ "metadata": { "approval_describe": "  " } }),
            json!({ "metadata": { "approval_describe": 3 } }),
        ] {
            assert_eq!(describer_of(&row), None, "{row}");
        }
    }
}
