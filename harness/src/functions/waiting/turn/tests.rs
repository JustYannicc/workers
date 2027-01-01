use super::*;
use crate::functions::waiting::for_person;
use serde_json::json;

fn entry(kind: Kind, state: State, since_ms: Option<i64>, until_ms: Option<i64>) -> Entry {
    Entry {
        title: Some("Failed! Please stop and ask me.".into()),
        since_ms,
        until_ms,
        ..Entry::new("private".into(), kind, state, None)
    }
}

fn last(status: TurnStatus) -> LastTurn {
    LastTurn {
        status,
        began_at: 5,
        ended_at: status.is_terminal().then_some(12),
        continues: false,
        holds_queue: false,
    }
}

// Prevents: words on an entry deciding whose turn it is, or reaching the answer.
#[test]
fn whose_turn_it_is() {
    let failed = last(TurnStatus::Failed);
    let stopped = last(TurnStatus::Cancelled);
    let running = last(TurnStatus::Running);
    let timer = entry(Kind::Timer, State::Waiting, Some(2), Some(20));
    let card = entry(Kind::Question, State::NeedsYou, Some(10), None);
    let cases = [
        // Prevents: an empty chat looking as if it will go on by itself.
        (vec![], None, json!({"whose":"idle","also":[]})),
        // Prevents: the last turn's start used for the time it failed.
        (
            vec![],
            Some(failed),
            json!({"whose":"person","why":"failed","since_ms":12,"also":[]}),
        ),
        // Prevents: an end time invented for an older record.
        (
            vec![],
            Some(LastTurn {
                ended_at: None,
                ..failed
            }),
            json!({"whose":"person","why":"failed","also":[]}),
        ),
        // Prevents: a failure calling the person while a timer will bring the chat back.
        (
            vec![timer.clone()],
            Some(failed),
            json!({"whose":"waiting","why":"timer","since_ms":2,"until_ms":20,
                "also":[{"whose":"waiting","why":"failed","since_ms":12}]}),
        ),
        // Prevents: an older failure standing before the wait that brings the chat back.
        (
            vec![entry(Kind::Observer, State::Waiting, Some(30), None)],
            Some(failed),
            json!({"whose":"waiting","why":"observer","since_ms":30,"until_event":true,
                "also":[{"whose":"waiting","why":"failed","since_ms":12}]}),
        ),
        // Prevents: a failed turn that already took the next message asking for a retry.
        (
            vec![],
            Some(LastTurn {
                continues: true,
                ..failed
            }),
            json!({"whose":"chat","why":"continuing","also":[]}),
        ),
        // Prevents: a message held for retry disappearing behind its failure.
        (
            vec![],
            Some(LastTurn {
                holds_queue: true,
                ..failed
            }),
            json!({"whose":"person","why":"held_messages","since_ms":12,
                "also":[{"whose":"person","why":"failed","since_ms":12}]}),
        ),
        // Prevents: a stop or a server nobody waits for asking the person to act.
        (
            vec![entry(Kind::Server, State::Running, Some(1), None)],
            Some(stopped),
            json!({"whose":"idle","also":[]}),
        ),
        // Prevents: a running turn hiding a card, or the card hiding the turn and timer.
        (
            vec![timer, card],
            Some(running),
            json!({"whose":"person","why":"card","since_ms":10,"also":[
                {"whose":"chat","why":"running","since_ms":5},
                {"whose":"waiting","why":"timer","since_ms":2,"until_ms":20}
            ]}),
        ),
        // Prevents: an unknown age hiding the oldest known reason to act.
        (
            vec![
                entry(Kind::Question, State::NeedsYou, None, None),
                entry(Kind::Action, State::NeedsYou, Some(8), None),
            ],
            Some(failed),
            json!({"whose":"person","why":"action","since_ms":8,"also":[
                {"whose":"person","why":"failed","since_ms":12},
                {"whose":"person","why":"card"}
            ]}),
        ),
        // Prevents: the age of a stuck observer counting from when it was set up.
        (
            vec![entry(Kind::Observer, State::Stuck, Some(2), Some(20))],
            None,
            json!({"whose":"person","why":"stuck_observer","since_ms":60021,
                "until_ms":20,"also":[]}),
        ),
        // Prevents: an event with no deadline ever looking late.
        (
            vec![entry(Kind::Observer, State::Waiting, None, None)],
            None,
            json!({"whose":"waiting","why":"observer","until_event":true,"also":[]}),
        ),
        // Prevents: work losing its own start time when the person is needed too.
        (
            vec![
                entry(Kind::Subagent, State::Waiting, Some(7), None),
                entry(Kind::Action, State::NeedsYou, Some(8), None),
                entry(Kind::Command, State::Waiting, Some(3), None),
            ],
            None,
            json!({"whose":"person","why":"action","since_ms":8,"also":[
                {"whose":"chat","why":"subagent","since_ms":7,"until_event":true},
                {"whose":"waiting","why":"command","since_ms":3,"until_event":true}
            ]}),
        ),
    ];
    for (items, turn, expected) in cases {
        let actual = serde_json::to_value(next(&items, turn, &[])).unwrap();
        assert_eq!(actual, expected, "{items:?} {turn:?}");
    }
}

// Prevents: a missing part looking empty or hiding what is known.
#[test]
fn an_unread_part_leaves_the_question_open() {
    let unread = &[Part::Turn];
    assert_eq!(
        json!(next(&[], None, unread)),
        json!({"whose":"unknown","also":[]})
    );
    let card = entry(Kind::Approval, State::NeedsYou, None, None);
    assert_eq!(json!(next(&[card], None, unread))["whose"], "person");
}

// Prevents: a stop hiding a held message, or a child's card missing at the top.
#[test]
fn a_childs_cards_still_count_after_a_stop() {
    for (kind, why) in [("message", "held_messages"), ("question", "card")] {
        let card = serde_json::from_value(json!({
            "id":"ny_q_1_a.q","revision":1,"kind":kind,"session_id":"a",
            "root_session_id":"s","ref":{"question_id":"q"},"since_ms":7,
            "harness":"iii","summary":"private","risk":"normal"
        }))
        .unwrap();
        let item = for_person("s", &card).unwrap();
        let result = json!(next(&[item], Some(last(TurnStatus::Cancelled)), &[]));
        assert_eq!(
            result,
            json!({"whose":"person","why":why,"since_ms":7,"also":[]})
        );
    }
}
