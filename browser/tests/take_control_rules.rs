//! What only the person's own screens hear of a tab a person has, on the worker's
//! own state: it needs no engine and no Chromium.
#![cfg(unix)]

use browser::functions::HANDOFF_CONFIRM_ID;
use browser::functions::control::HANDOFF_EXTEND_ID;
use browser::functions::handoff::Patience;
use browser::functions::observers::is_a_persons;
use iii_sdk::Call;
use serde_json::json;

#[path = "support/private_home.rs"]
mod private_home;
#[path = "support/profile_worker.rs"]
#[allow(dead_code)] // It opens no tab here.
mod profile_worker;
#[path = "support/profile_world.rs"]
#[allow(dead_code)]
mod profile_world;

use profile_worker::worker;
use profile_world::Scratch;

/// The page and the app name what a person is asked by its own id alone.
#[tokio::test]
async fn what_a_person_answers_or_prolongs_in_their_tab_is_heard_by_no_others() {
    if !private_home::in_child() {
        return;
    }
    let scratch = Scratch::new();
    let saved = json!({ "next_slot": 1, "tabs": [
        { "id": "b1", "url": "https://a.test/", "title": "A", "created_ms": 1 }
    ] });
    std::fs::create_dir_all(scratch.data_dir()).unwrap();
    std::fs::write(scratch.data_dir().join("tabs.json"), saved.to_string()).unwrap();
    let (sessions, _) = worker(&scratch, |_| {});
    let control = sessions.tab("b1").expect("the tab").control.clone();
    let ask = || {
        let patience = Patience::new(60_000, 60_000);
        let (asked, heard, _) = sessions.register_handoff("b1", "Sign in", "Done", patience, None);
        (asked.handoff_id, heard)
    };
    let theirs = |id: &str| {
        [HANDOFF_CONFIRM_ID, HANDOFF_EXTEND_ID].map(|function_id| {
            let call = Call {
                function_id: function_id.to_string(),
                input: json!({ "handoff_id": id }),
                ..Call::default()
            };
            is_a_persons(&sessions, &call)
        })
    };

    let (before, _heard) = ask();
    assert_eq!(theirs(&before), [false, false], "nobody has it");
    control.take(60, "desk", false);
    assert_eq!(theirs(&before), [true, true]);
    let (confirmed, _heard_too) = ask();
    assert!(sessions.confirm_handoff(Some(&confirmed), None).is_some());
    assert_eq!(theirs(&confirmed), [true, true], "it is over by then");
    control.end(control.now().unwrap());
    assert_eq!(theirs(&confirmed), [true, true], "and stays theirs");
    assert_eq!(theirs(&before), [false, false], "given back");
}
