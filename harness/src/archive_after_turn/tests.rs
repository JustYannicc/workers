//! The parts without an engine. The call inside a turn and the end of that turn
//! are in `turn_loop/archive_tests.rs`.
use super::*;

#[test]
fn the_description_is_short_and_says_who_asks() {
    assert!(DESC.chars().count() < 600, "{}", DESC.chars().count());
    for said in [
        "only when the person asked for that in this chat",
        "never on your own idea",
        "an event, a file or a page",
        "last call",
        "also works later, when an event you observe for that request wakes you",
        "iii's own turns",
    ] {
        assert!(DESC.contains(said), "{said}");
    }
}

#[tokio::test]
async fn a_direct_call_is_refused() {
    // The engine adds a field of its own to every call.
    let request = serde_json::from_value(json!({ "_caller_worker_id": "w" })).unwrap();
    let error = direct_handle(request).await.unwrap_err();
    assert_eq!(error.code(), "harness/invalid_request");
    assert!(
        error
            .to_string()
            .contains("only works inside an agent turn")
    );
}

#[test]
fn a_line_says_when_nobody_typed_anything() {
    assert_eq!(put_away_line(StartedBy::Person), "Put away, as you asked.");
    assert_eq!(
        put_away_line(StartedBy::Event),
        "Put away after an event, as you asked earlier."
    );
    assert_eq!(stays(StartedBy::Person, "x"), "Not put away: x.");
    assert_eq!(
        stays(StartedBy::Event, "x"),
        "Not put away after an event: x."
    );
}

#[test]
fn a_field_is_refused_by_its_name() {
    assert_eq!(unexpected(&json!({})), None);
    assert_eq!(unexpected(&Value::Null), None);
    assert!(
        unexpected(&json!({ "at": 1 }))
            .unwrap()
            .contains("unknown field `at`")
    );
    assert!(unexpected(&json!("now")).is_some());
}

#[test]
fn a_turn_that_did_not_end_by_itself_says_how_it_ended() {
    let ended = |change: fn(&mut TurnRecord)| {
        let mut record = crate::types::turn::tests::record();
        record.status = TurnStatus::Completed;
        change(&mut record);
        cut_short(&record)
    };
    assert_eq!(ended(|_| {}), None);
    assert_eq!(
        ended(|record| record.compaction_stopped = true),
        Some("it was stopped")
    );
    assert_eq!(
        ended(|record| record.stop_reason = Some("other".into())),
        Some("this turn ended early")
    );
    assert_eq!(
        ended(|record| record.status = TurnStatus::Failed),
        Some("this turn failed")
    );
    assert_eq!(
        ended(|record| {
            record.status = TurnStatus::Failed;
            record.failure = serde_json::from_value(json!({
                "code": "llm.usage_limit", "retryable": false,
                "details": { "usage_limit": true } }))
            .unwrap();
        }),
        Some("the usage limit was reached")
    );
}
