//! What only the person's own screens hear of, and the one event this worker
//! observes itself: a turn that ended waits for nobody any more.

use iii_sdk::{Call, Capture, Observed, Source};
use schemars::JsonSchema;
use serde::Deserialize;

use super::*;

/// Whether `call` is about a tab a person has, with `held` for those they have
/// now. So is one that says their word, that tells what was recorded while they
/// had the tab, or only that who works in it changed.
fn is_of_a_held_tab(call: &Call, held: impl Fn(Option<&str>) -> bool) -> bool {
    let field = |name: &str| call.input.get(name);
    let is = |value: Option<&serde_json::Value>| value.and_then(|v| v.as_bool()) == Some(true);
    if field("holder").is_some_and(|word| word.is_string())
        || is(field("control"))
        || is(field("while_held"))
        || is(field("entry").and_then(|entry| entry.get("while_held")))
    {
        return true;
    }
    if call.function_id == SESSIONS_LIST_ID {
        // Its answer has every tab, for whoever asked: also a script.
        let listed = call
            .output
            .as_ref()
            .and_then(|out| out["sessions"].as_array());
        let told = listed.is_some_and(|tabs| tabs.iter().any(|tab| tab["hold"].is_object()));
        return told || held(None);
    }
    // A call that opens a tab names it in its answer.
    let answered = call.output.as_ref().and_then(|out| out.get("session_id"));
    let tabs = [field("session_id"), answered];
    let mut named = tabs.into_iter().flatten().filter_map(|id| id.as_str());
    named.any(|id| held(Some(id)))
}

/// Whether only the person's own screens hear of `call`: it is about a tab they
/// have control of, or about a profile that is closed to agents.
pub fn is_a_persons(sessions: &Sessions, call: &Call) -> bool {
    // With an id whether they have that tab, without one whether they have any.
    let held = |id: Option<&str>| {
        let tabs = sessions.list_tabs();
        tabs.iter()
            .any(|tab| id.is_none_or(|id| tab.id == id) && tab.control.held())
    };
    // What a person is asked is answered, or prolonged, by its own id alone.
    let asked = call.input.get("handoff_id").and_then(|id| id.as_str());
    let asked_in = asked.and_then(|id| sessions.handoff_session(id));
    sessions.hidden_from_agents(&call.function_id, &call.input)
        || asked_in.is_some_and(|id| held(Some(&id)))
        || is_of_a_held_tab(call, held)
}

const ON_TURN_ENDED_FN: &str = "browser::on-turn-ended";
const TURN_COMPLETED_FN: &str = "harness::on-turn-completed";

/// What this worker reads of the harness's event.
#[derive(Debug, Deserialize, JsonSchema)]
struct TurnEnded {
    session_id: String,
}

/// A turn that ended, however it did, waits for no person any more: what it
/// asked of one goes. The observer stays pending while there is no harness.
pub fn observe_turn_ends(iii: &Arc<IIIClient>, sessions: &Arc<Sessions>) {
    let sx = sessions.clone();
    iii.register_function(
        ON_TURN_ENDED_FN,
        RegisterFunction::new_async(move |delivered: Observed<serde_json::Value, TurnEnded>| {
            let sx = sx.clone();
            async move {
                if let Some(turn) = delivered.output {
                    sx.drop_handoffs_of(&turn.session_id);
                }
                Ok::<_, Error>(pick::AckOutput { ok: true })
            }
        })
        .description("Internal: drop the handoffs a turn that ended still waited for.")
        .metadata(json!({ "internal": true })),
    );
    iii.observe(
        Source::function(TURN_COMPLETED_FN).capture([Capture::Output]),
        ON_TURN_ENDED_FN,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn called(function_id: &str, input: serde_json::Value) -> Call {
        Call {
            function_id: function_id.to_string(),
            input,
            ..Call::default()
        }
    }

    #[test]
    fn a_call_about_a_tab_a_person_has_is_known() {
        let typed = called(ACT_ID, json!({ "session_id": "b1", "text": "x" }));
        let held = |id: Option<&str>| id.is_none_or(|id| id == "b1");
        assert!(is_of_a_held_tab(&typed, held));
        assert!(!is_of_a_held_tab(&typed, |_| false));
        let other = called(ACT_ID, json!({ "session_id": "b2" }));
        assert!(!is_of_a_held_tab(&other, held));
        let mut opened = called(SESSIONS_START_ID, json!({ "url": "https://a.test/" }));
        opened.output = Some(json!({ "session_id": "b1", "url": "https://a.test/?code=1" }));
        assert!(is_of_a_held_tab(&opened, held), "taken as it opened");
        assert!(!is_of_a_held_tab(&opened, |_| false));
        // Given back since: the word stays the person's, and so does what was
        // recorded while they had the tab.
        for theirs in [
            json!({ "session_id": "b1", "holder": "desk" }),
            json!({ "session_id": "b1", "while_held": true }),
            json!({ "session_id": "b1", "entry": { "seq": 1, "while_held": true } }),
        ] {
            assert!(is_of_a_held_tab(&called("browser::on-x", theirs), |_| {
                false
            }));
        }
    }

    #[test]
    fn so_is_a_list_with_such_a_tab() {
        // A script asks without a word: its answer has every address.
        let mut listed = called(SESSIONS_LIST_ID, json!({}));
        assert!(is_of_a_held_tab(&listed, |id| id.is_none()));
        // Given back between the answer and its delivery.
        listed.output = Some(json!({ "sessions": [{ "url": "x", "hold": { "yours": false } }] }));
        assert!(is_of_a_held_tab(&listed, |_| false));
        listed.output = Some(json!({ "sessions": [{ "url": "x" }] }));
        assert!(!is_of_a_held_tab(&listed, |_| false));
    }

    #[test]
    fn so_is_one_that_only_tells_who_works_in_a_tab() {
        let update = |control: bool| {
            let mut event = json!({ "session_id": "b1", "active": true });
            if control {
                event["control"] = json!(true);
            }
            called("browser::on-session-updated", event)
        };
        assert!(is_of_a_held_tab(&update(true), |_| false));
        assert!(!is_of_a_held_tab(&update(false), |_| false), "a new title");
    }

    #[test]
    fn a_turn_that_ended_is_read_from_the_envelope() {
        let read = |more: serde_json::Value| {
            let mut envelope = json!({
                "observer_id": "o", "activation_id": "a", "invocation_id": "i",
                "function_id": TURN_COMPLETED_FN, "status": "success",
                "started_at_ms": 1, "duration_ms": 0.5,
            });
            let more = more.as_object().unwrap().clone();
            envelope.as_object_mut().unwrap().extend(more);
            let read: Observed<serde_json::Value, TurnEnded> =
                serde_json::from_value(envelope).unwrap();
            read.output.map(|turn| turn.session_id)
        };
        let ended = json!({ "output": { "session_id": "s-agent", "status": "cancelled" } });
        assert_eq!(read(ended).as_deref(), Some("s-agent"));
        assert_eq!(read(json!({})), None, "it failed");
    }
}
