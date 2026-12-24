//! Thin wrappers around the harness's `harness::function::resolve` and
//! `harness::filesystem::*` control-plane functions (contracts.md §
//! Filesystem grant control-plane functions). All three filesystem RPCs
//! respond `{session_id, roots: string[], every_session: string[]}` — plain
//! strings, no timestamps/attribution. An older harness sends no
//! `every_session`.

use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient};
use serde_json::{Value, json};

pub async fn function_resolve(iii: &IIIClient, payload: Value) -> Result<Value, Error> {
    iii.call(CallRequest {
        function_id: "harness::function::resolve".into(),
        payload,
        action: None,
        timeout_ms: None,
    })
    .await
}

fn parse_roots(reply: &Value, field: &str) -> Vec<String> {
    reply
        .get(field)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The session's current durable filesystem grants (may be empty; never an
/// error on "no grants" — only on transport/RPC failure, e.g. an older
/// harness that doesn't implement this control plane yet).
pub async fn filesystem_grants(iii: &IIIClient, session_id: &str) -> Result<Vec<String>, Error> {
    let reply = iii
        .call(CallRequest {
            function_id: "harness::filesystem::grants".into(),
            payload: json!({ "session_id": session_id }),
            action: None,
            timeout_ms: None,
        })
        .await?;
    Ok(parse_roots(&reply, "roots"))
}

/// Add a durable filesystem grant, for the session or for every one. Returns
/// whether it holds as long as asked: a harness that knows no `every_session`
/// keeps it for this session only.
pub async fn filesystem_grant(
    iii: &IIIClient,
    session_id: &str,
    root: &str,
    every_session: bool,
) -> Result<bool, Error> {
    let mut payload = json!({ "session_id": session_id, "root": root });
    if every_session {
        payload["every_session"] = json!(true);
    }
    let reply = iii
        .call(CallRequest {
            function_id: "harness::filesystem::grant".into(),
            payload,
            action: None,
            timeout_ms: None,
        })
        .await?;
    Ok(!every_session
        || parse_roots(&reply, "every_session")
            .iter()
            .any(|r| r == root))
}
