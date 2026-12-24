use super::*;
use serde_json::json;

const SECOND: i64 = 1000;

fn watch(thread_ts: Option<&str>, user: Option<&str>) -> Watch {
    let thing = Thing {
        workspace: "default".into(),
        channel: Some("C1".into()),
        thread_ts: thread_ts.map(str::to_string),
        user: user.map(str::to_string),
    };
    let expires_at = DateTime::from_timestamp_millis(10 * GRACE_MS).unwrap();
    Watch::new("w1".into(), thing, expires_at, "100.0", None)
}

fn message(ts: &str, fields: serde_json::Value) -> MessageArrived {
    let mut message = json!({
        "event_id": format!("slack:default:C1:{ts}"), "workspace": "default", "channel": "C1",
        "ts": ts, "user": "U1", "own": false, "kind": "message", "use_user_token": false,
        "bridge_answers": false,
    });
    let fields = fields.as_object().unwrap().clone();
    message.as_object_mut().unwrap().extend(fields);
    serde_json::from_value(message).unwrap()
}

fn restarted(watch: &Watch) -> Watch {
    serde_json::from_value(serde_json::to_value(watch).unwrap()).unwrap()
}

#[test]
fn a_burst_is_one_event_and_the_same_message_is_told_once() {
    let mut watch = watch(None, None);
    watch.offer(&message("101.0", json!({})), 0);
    watch.offer(&message("102.0", json!({})), 3 * SECOND);
    assert_eq!(watch.due(7 * SECOND), None, "more may come");
    let event = watch.due(8 * SECOND).unwrap();
    assert_eq!(event.messages.len(), 2);
    assert_eq!(
        (event.kind, event.final_event),
        (EventKind::Messages, false)
    );
    assert_eq!(watch.due(9 * SECOND).unwrap().event_id, event.event_id);
    watch.told(8 * SECOND);
    // Found again by the other source, also after a restart.
    let mut watch = restarted(&watch);
    watch.offer(&message("102.0", json!({})), 9 * SECOND);
    assert_eq!(watch.due(60 * SECOND), None);
    watch.offer(&message("103.0", json!({})), 60 * SECOND);
    assert_ne!(watch.due(65 * SECOND).unwrap().event_id, event.event_id);
}

#[test]
fn a_burst_that_never_stops_is_told_after_half_a_minute() {
    let mut watch = watch(None, None);
    for n in 0..=10 {
        watch.offer(
            &message(&format!("{}.0", 101 + n), json!({})),
            3 * n * SECOND,
        );
    }
    assert!(watch.due(29 * SECOND).is_none());
    assert_eq!(watch.due(30 * SECOND).unwrap().messages.len(), 11);
}

#[test]
fn what_nobody_should_hear_of() {
    let mut watch = watch(None, None);
    for fields in [
        json!({ "own": true }),
        json!({ "bridge_answers": true }),
        json!({ "kind": "notice", "subtype": "channel_join" }),
        json!({ "kind": "edited" }),
        json!({ "channel": "C2" }),
        json!({ "workspace": "partner" }),
        json!({ "ts": "099.0" }),
    ] {
        let id = fields.to_string();
        let mut message = message("101.0", fields);
        message.event_id = id.clone();
        watch.offer(&message, 0);
        assert!(watch.held.is_empty(), "{id}");
    }
    assert!(watch.live());
}

#[test]
fn a_thread_and_a_person_are_only_that() {
    let mut thread = watch(Some("50.0"), None);
    thread.offer(&message("101.0", json!({})), 0);
    thread.offer(
        &message("102.0", json!({ "thread_ts": "60.0", "kind": "reply" })),
        0,
    );
    assert!(thread.held.is_empty());
    thread.offer(
        &message("103.0", json!({ "thread_ts": "50.0", "kind": "reply" })),
        0,
    );
    assert_eq!(thread.held.len(), 1);

    let mut person = watch(None, Some("U1"));
    person.offer(&message("101.0", json!({ "user": "U2" })), 0);
    assert!(person.held.is_empty());
    person.offer(
        &message("102.0", json!({ "thread_ts": "60.0", "kind": "reply" })),
        0,
    );
    assert_eq!(person.held.len(), 1);
}

#[test]
fn news_without_an_observer_waits_and_is_told_once_together() {
    let mut watch = watch(None, None);
    watch.offer(&message("101.0", json!({})), 0);
    watch.pass(true, 5 * SECOND);
    assert!(watch.due(5 * SECOND).is_some());
    watch.told(5 * SECOND);
    // The observer delivered once and is gone; two more messages arrive.
    watch.pass(false, 6 * SECOND);
    watch.offer(&message("102.0", json!({})), 10 * SECOND);
    watch.offer(&message("103.0", json!({})), 900 * SECOND);
    watch.pass(false, 1000 * SECOND);
    assert!(watch.live());
    // The agent observes again at the end of its turn.
    watch.pass(true, 1200 * SECOND);
    let event = watch.due(1200 * SECOND).unwrap();
    let told: Vec<_> = event.messages.iter().map(|m| m.ts.as_str()).collect();
    assert_eq!(told, ["102.0", "103.0"]);
    watch.told(1200 * SECOND);
    assert_eq!(watch.due(1300 * SECOND), None);
}

#[test]
fn it_ends_without_a_word_when_nobody_observes_for_an_hour() {
    let mut watch = watch(None, None);
    watch.offer(&message("101.0", json!({})), 0);
    watch.pass(false, 0);
    watch.pass(false, GRACE_MS - 1);
    assert!(watch.live());
    watch.pass(false, GRACE_MS);
    assert_eq!(watch.stopped_because, Some(StoppedBecause::NoObserver));
    assert_eq!(watch.due(GRACE_MS + SECOND), None);
}

#[test]
fn it_expires_once_with_what_was_held() {
    let mut watch = watch(None, None);
    let end = 10 * GRACE_MS;
    watch.offer(&message("101.0", json!({})), end - 1);
    watch.pass(true, end);
    let event = watch.due(end).unwrap();
    assert_eq!((event.kind, event.final_event), (EventKind::Ended, true));
    assert_eq!(event.stopped_because, Some(StoppedBecause::Expired));
    assert_eq!(event.messages.len(), 1);
    watch.told(end);
    watch.pass(true, end + SECOND);
    assert_eq!(watch.due(end + SECOND), None);
}

#[test]
fn the_last_event_waits_for_an_observer_too_but_not_for_ever() {
    let mut watch = watch(None, None);
    watch.read(
        Read {
            gone: true,
            ..Read::default()
        },
        0,
    );
    assert_eq!(watch.status, Status::Completed);
    watch.pass(false, 0);
    assert!(watch.final_due);
    watch.pass(false, GRACE_MS);
    assert!(!watch.final_due);
    assert_eq!(watch.stopped_because, Some(StoppedBecause::Done));
}

#[test]
fn an_archived_channel_is_done() {
    let mut watch = watch(None, None);
    let archived = json!({ "kind": "notice", "subtype": "channel_archive", "own": true });
    watch.offer(&message("101.0", archived), 0);
    assert_eq!(watch.stopped_because, Some(StoppedBecause::Done));
    assert!(watch.due(0).unwrap().final_event);
}

#[test]
fn eight_failed_reads_end_it_and_seven_do_not() {
    let mut watch = watch(None, None);
    let failed = |failures| Read {
        failures,
        last_error: Some("channel_not_found".into()),
        ..Read::default()
    };
    watch.read(failed(7), 0);
    assert!(watch.live());
    assert_eq!(watch.last_error.as_deref(), Some("channel_not_found"));
    watch.read(failed(8), 0);
    assert_eq!(watch.stopped_because, Some(StoppedBecause::Unreadable));
}

#[test]
fn two_apps_that_answer_each_other_stop_after_ten_rounds() {
    let round = |watch: &mut Watch, n: i64, answer: bool, by: serde_json::Value| {
        let now = 100 * n * SECOND;
        watch.offer(&message(&format!("{}.5", 101 + n), by), now);
        assert!(watch.due(now + QUIET_MS).is_some(), "round {n}");
        watch.told(now + QUIET_MS);
        if answer {
            watch.offer(
                &message(&format!("{}.7", 101 + n), json!({ "own": true })),
                now + QUIET_MS,
            );
        }
    };
    let app = || json!({ "bot_id": "B2" });
    let mut talk = watch(None, None);
    for n in 0..=9 {
        round(&mut talk, n, true, app());
    }
    assert!(talk.live());
    round(&mut talk, 10, true, app());
    assert_eq!(talk.stopped_because, Some(StoppedBecause::NoProgress));
    assert!(talk.final_due);

    // Alerts nobody answers, and a person who joins in, are no loop.
    let mut alerts = watch(None, None);
    for n in 0..=30 {
        round(&mut alerts, n, false, app());
    }
    assert!(alerts.live());
    let mut helped = watch(None, None);
    for n in 0..=30 {
        round(
            &mut helped,
            n,
            true,
            if n % 5 == 0 { json!({}) } else { app() },
        );
    }
    assert!(helped.live());
}

#[test]
fn a_restart_keeps_what_is_held_and_where_reading_stopped() {
    let mut watch = watch(None, None);
    watch.offer(&message("101.0", json!({})), 0);
    let mut look = Look::from("100.0");
    look.top = "101.0".into();
    watch.read(
        Read {
            looked: true,
            look,
            ..Read::default()
        },
        0,
    );
    let watch = restarted(&watch);
    assert_eq!(watch.status, Status::Active);
    assert_eq!(watch.look.top, "101.0");
    assert_eq!(watch.due(QUIET_MS).unwrap().messages.len(), 1);
}
