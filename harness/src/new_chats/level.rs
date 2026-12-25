//! The permission level of a new chat (Manual, Auto or Full), which
//! approval-gate keeps by chat.
use std::time::Duration;

use iii_sdk::protocol::CallRequest;
use serde_json::json;

use crate::deps::Deps;

const GET_SETTINGS_ID: &str = "approval::get-settings";
const GATE_MS: u64 = 2_000;

/// Whether the chat asks for nothing. A chat without an id yet has the gate's
/// default level. Doubt is a no: no gate, an error, no answer in time.
pub(super) async fn is_full(deps: &Deps, session_id: Option<&str>) -> bool {
    let unknown = || uuid::Uuid::new_v4().to_string();
    let session_id = session_id.map_or_else(unknown, str::to_string);
    let call = deps.iii.call(CallRequest {
        function_id: GET_SETTINGS_ID.to_string(),
        payload: json!({ "session_id": session_id }),
        action: None,
        timeout_ms: Some(GATE_MS),
    });
    let limit = Duration::from_millis(GATE_MS + 500);
    let answer = tokio::time::timeout(limit, call).await;
    matches!(answer, Ok(Ok(answer)) if answer["settings"]["mode"] == "full")
}
