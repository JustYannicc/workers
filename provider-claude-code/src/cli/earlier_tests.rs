use super::*;
use crate::cli::sess::Turn;
use crate::cli::worker::tests_support::{calls, notices, record_calls, reply, worker};

const TEXT: &str = "<earlier_conversation>\nThe build is red.\n</earlier_conversation>";

/// A worker with the conversation `c1`, whose Claude Code just started on
/// nothing. The harness answers `answer`.
fn started(root: &std::path::Path, answer: Value) -> Arc<Worker> {
    let w = worker(root);
    record_calls(&w);
    reply(&w, RENDER_FN, move |_| answer.clone());
    let mut s = Sess::new("c1", "/w");
    s.turn = Some(Turn::new("t1", 1));
    s.earlier = Some(Owed::default());
    w.world().sessions.insert("c1".into(), s);
    w
}

fn asked(w: &Worker) -> Vec<Value> {
    calls(w)
        .into_iter()
        .filter(|(function, _)| function == RENDER_FN)
        .map(|(_, payload)| payload["before_entry_id"].clone())
        .collect()
}

fn owed(w: &Worker) -> Option<Owed> {
    w.with("c1", |s| s.earlier.clone()).flatten()
}

/// Claude Code's transcript shows `text` as the person's message.
async fn shows(w: &Arc<Worker>, text: &str) {
    let line =
        json!({ "type": "user", "uuid": "u1", "message": { "role": "user", "content": text } });
    w.on_user("c1", &line).await;
}

// Prevents: the earlier messages lost with a start that failed after they were
// typed, or told again with every message.
#[tokio::test]
async fn they_are_owed_until_claude_code_shows_the_message_they_came_with() {
    let root = tempfile::tempdir().unwrap();
    let w = started(root.path(), json!({ "text": TEXT, "omitted": null }));
    let first = w.earlier_for("c1", "Fix it.", Some("e1")).await;
    assert_eq!(first.as_deref(), Some(TEXT));
    // The typing failed; the retry brings them again, up to the same entry.
    w.with("c1", not_sent);
    let again = w.earlier_for("c1", "Fix it.", Some("e2")).await;
    assert_eq!(again.as_deref(), Some(TEXT));
    assert_eq!(asked(&w), [json!("e1"), json!("e1")]);

    shows(&w, &format!("{TEXT}\n\nFix it.")).await;
    assert_eq!(owed(&w), None);
    assert_eq!(w.earlier_for("c1", "And now?", Some("e3")).await, None);
    assert_eq!(asked(&w).len(), 2);
}

// Prevents: a command typed behind the earlier messages, where Claude Code
// reads it as plain words; and what came before the command lost with it.
#[tokio::test]
async fn a_command_goes_alone_and_the_next_message_brings_them() {
    for command in ["/review", "!ls", "& build it"] {
        let root = tempfile::tempdir().unwrap();
        let w = started(root.path(), json!({ "text": TEXT, "omitted": null }));
        assert_eq!(w.earlier_for("c1", command, Some("e1")).await, None);
        assert!(asked(&w).is_empty(), "{command}");
        shows(&w, command).await;
        w.with("c1", |s| s.turn = Some(Turn::new("t2", 2)));
        let next = w.earlier_for("c1", "# Plan\nFix it.", Some("e2")).await;
        assert_eq!(next.as_deref(), Some(TEXT), "{command}");
        assert_eq!(asked(&w), [json!("e1")], "{command}");
    }
}

// Prevents: a conversation that goes on without its earlier messages and with
// no word of it, or never gets them.
#[tokio::test]
async fn a_harness_that_cannot_render_them_is_said_and_asked_again() {
    let root = tempfile::tempdir().unwrap();
    let w = started(root.path(), json!({ "__error": "timeout: no answer" }));
    assert_eq!(w.earlier_for("c1", "Fix it.", Some("e1")).await, None);
    assert_eq!(notices(&w).len(), 1);
    let (_, notice) = calls(&w).pop().unwrap();
    assert_eq!(notice["custom"]["data"]["reason"], "context_deferred");
    shows(&w, "Fix it.").await;

    reply(&w, RENDER_FN, |_| json!({ "text": TEXT, "omitted": null }));
    let next = w.earlier_for("c1", "And now?", Some("e2")).await;
    assert_eq!(next.as_deref(), Some(TEXT));
    assert_eq!(asked(&w), [json!("e1"), json!("e1")]);
}

// Prevents: a new conversation, or one on an older harness, asked about at
// every message.
#[tokio::test]
async fn nothing_before_and_an_older_harness_owe_nothing() {
    for answer in [
        Value::Null,
        json!({ "__error": "function_not_found: Function harness::handoff::render not found" }),
    ] {
        let root = tempfile::tempdir().unwrap();
        let w = started(root.path(), answer);
        assert_eq!(w.earlier_for("c1", "Hi.", Some("e1")).await, None);
        assert_eq!(owed(&w), None);
        assert!(notices(&w).is_empty());
    }
}

// Prevents: a worker that restarts before the message is typed forgetting that
// Claude Code never heard what came before.
#[tokio::test]
async fn they_stay_owed_over_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let w = started(root.path(), Value::Null);
    let before = Owed {
        before: Some("e1".into()),
        sent: false,
    };
    w.with("c1", |s| s.earlier = Some(before.clone()));
    w.save_now().await.unwrap();
    let again = worker(root.path());
    record_calls(&again);
    again.load_state().await;
    assert_eq!(owed(&again), Some(before));
}
