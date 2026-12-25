//! The permission level of a new chat (Manual, Auto or Full), which
//! approval-gate keeps by chat.
use std::time::Duration;

use iii_sdk::protocol::CallRequest;
use serde_json::json;

use crate::deps::Deps;

const GET_SETTINGS_ID: &str = "approval::get-settings";
const GATE_MS: u64 = 2_000;

/// How much the chat asks. A chat without an id yet has the gate's default
/// level. `None` is doubt: no gate, an error, no answer in time.
pub(super) enum Level {
    /// Nothing.
    Full,
    /// Manual or Auto, or a level a later gate adds.
    Asks,
}

pub(super) async fn of(deps: &Deps, session_id: Option<&str>) -> Option<Level> {
    let unknown = || uuid::Uuid::new_v4().to_string();
    let session_id = session_id.map_or_else(unknown, str::to_string);
    let call = deps.iii.call(CallRequest {
        function_id: GET_SETTINGS_ID.to_string(),
        payload: json!({ "session_id": session_id }),
        action: None,
        timeout_ms: Some(GATE_MS),
    });
    let limit = Duration::from_millis(GATE_MS + 500);
    let answer = tokio::time::timeout(limit, call).await.ok()?.ok()?;
    match answer["settings"]["mode"].as_str()? {
        "full" => Some(Level::Full),
        _ => Some(Level::Asks),
    }
}
