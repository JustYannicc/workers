//! A snoozed conversation comes back by itself when it needs the person:
//! something waits on them, its turn failed and none follows, or they write in
//! it. `session-manager` keeps the snooze; what needs the person only the
//! harness knows.

use crate::deps::Deps;

/// The session metadata key of a snooze (`session::snooze`).
const SNOOZED_KEY: &str = "snoozed";

/// Whether the session itself is asleep at `now` (epoch ms), as
/// `session-manager` counts it: marked, and its `until` is ahead or absent. A
/// sub-agent or a side chat is never marked; it sleeps with its main
/// conversation.
pub(crate) fn is_asleep(metadata: &serde_json::Map<String, serde_json::Value>, now: i64) -> bool {
    let Some(snoozed) = metadata.get(SNOOZED_KEY) else {
        return false;
    };
    snoozed["at"].is_i64() && snoozed["until"].as_i64().is_none_or(|until| until > now)
}

/// A turn of the conversation has just failed, and no queued message follows it
/// at once. An observer that may start one later holds nothing back. Called
/// where a turn ends, not where its status is written: that is written again
/// whenever somebody asks, and an old failure ends no later snooze.
pub(crate) fn turn_failed(deps: &Deps, session_id: &str) {
    wake(
        deps,
        session_id,
        crate::types::message::AgentMessage::now_ms(),
    );
}

/// End the snooze of a main conversation, unless it began after `since`
/// (epoch ms): a question that was open when the person said "later" does not
/// bring it back. In the background and best effort: nobody waits for it, and
/// a session-manager without snooze has none to end.
pub(crate) fn wake(deps: &Deps, session_id: &str, since: i64) {
    let (deps, session_id) = (deps.clone(), session_id.to_string());
    tokio::spawn(async move {
        if let Err(error) = deps.session().await.unsnooze(&session_id, since).await {
            tracing::debug!(%session_id, %error, "the conversation was not woken");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn asleep_until_its_time_or_without_one_for_good() {
        let asleep = |snoozed: serde_json::Value| {
            is_asleep(json!({ "snoozed": snoozed }).as_object().unwrap(), 10)
        };
        assert!(asleep(json!({ "at": 1, "until": 11 })));
        assert!(!asleep(json!({ "at": 1, "until": 10 })));
        assert!(asleep(json!({ "at": 1 })));
        for other in [json!(null), json!(true), json!({ "until": 11 })] {
            assert!(!asleep(other));
        }
        assert!(!is_asleep(&serde_json::Map::new(), 10));
    }
}
