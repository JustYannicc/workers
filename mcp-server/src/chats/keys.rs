//! A chat's key. It ends here: everything past this module knows its digest.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::bus::{Bus, BusError};

const PREFIX: &str = "iii_chat_";
const CHECK: &str = "harness::chat-key::check";
const CHECK_TIMEOUT_MS: u64 = 5_000;
/// The harness's code for every key it does not take.
pub(super) const REFUSED: &str = "chat_key.refused";
/// Its code for a good key while no turn of its chat runs.
pub(super) const NO_TURN: &str = "chat_key.no_turn";

/// No `Debug`, no `Display`: it cannot end up in a log line by accident.
pub(super) struct Key(String);

impl Key {
    /// `iii_chat_` and 64 lowercase hex characters, nothing else.
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let hex = raw.strip_prefix(PREFIX)?;
        (hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then(|| Self(raw.to_owned()))
    }

    pub(super) fn digest(&self) -> String {
        sha256(self.0.as_bytes())
    }

    pub(super) fn is_in(&self, text: &str) -> bool {
        text.contains(&self.0)
    }
}

pub(super) fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Call a function of the harness. It refuses with a code and a message as one
/// JSON object, which the engine passes on inside an `invocation_failed`.
pub(super) async fn ask<B: Bus>(
    bus: &B,
    function_id: &str,
    input: Value,
    timeout_ms: u64,
) -> Result<Value, BusError> {
    bus.call(function_id, input, Some(timeout_ms))
        .await
        .map_err(|e| {
            let refusal = e
                .message
                .find('{')
                .and_then(|at| serde_json::from_str::<Value>(&e.message[at..]).ok());
            match refusal.as_ref().map(|r| (&r["code"], &r["message"])) {
                Some((Value::String(code), Value::String(message))) => BusError::new(code, message),
                _ => e,
            }
        })
}

#[derive(Debug, PartialEq)]
pub(super) enum Check {
    Valid,
    /// Wrong, replaced or revoked: the harness does not say which.
    Refused,
    /// The harness did not answer, and no answer is no permission.
    Unknown(String),
}

/// Ask the harness about a digest. Never cached: a revoked key stops at once.
pub(super) async fn check<B: Bus>(bus: &B, digest: &str) -> Check {
    match ask(bus, CHECK, json!({ "digest": digest }), CHECK_TIMEOUT_MS).await {
        Ok(chat) if chat["session_id"].as_str().is_some_and(|s| !s.is_empty()) => Check::Valid,
        Ok(_) => Check::Unknown(format!("{CHECK} named no chat")),
        // Listing tools needs no turn. A call then hears that none runs.
        Err(e) if e.code == NO_TURN => Check::Valid,
        Err(e) if e.code == REFUSED => Check::Refused,
        Err(e) => Check::Unknown(e.to_string()),
    }
}
