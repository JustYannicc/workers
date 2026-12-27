//! A conversation over the stream from its message to its end, with a stand-in
//! for Claude Code that keeps a transcript as Claude Code does.

use super::way::Way;
use crate::cli::owner::tests::fake_worker_with;
use crate::cli::sess::{Turn, Want};
use crate::cli::worker::{Worker, slug_for, tests_support::calls};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Answers every message with "ok", one that says `wait` only once it is
/// stopped, and one that says `busy` after the end of a turn of its own. One
/// that says `refuse` or `ignore` runs on, whatever becomes of its Stop, and one
/// that says `deaf` ends without an answer to that. Knows the background session
/// until it is told to stop it.
const CLAUDE: &str = r##"#!/bin/bash
root=ROOT
echo "$*" >> "$root/calls"
case "$1" in
agents)
  if [ -e "$root/stopped" ]; then echo '[]'; else
    echo '[{"id":"ab12cd34","pid":7,"kind":"background","sessionId":"u1","status":"idle"}]'
  fi ;;
stop) touch "$root/stopped" ;;
--output-format*)
  for arg in "$@"; do case "$arg" in --session-id=*|--resume=*) session=${arg#*=} ;; esac; done
  file="PROJECT/$session.jsonl"
  for arg in "$@"; do case "$arg" in --resume=*) from=${arg#*=} ;; --resume-session-at=*) at=${arg#*=} ;; esac; done
  if [ -n "$at" ]; then
    if ! grep -q "\"uuid\":\"$at\"" "PROJECT/$from.jsonl"; then echo "No message found with message.uuid of: $at" >&2; exit 1; fi
    sed "/\"uuid\":\"$at\"/q" "PROJECT/$from.jsonl" > "$file"
  fi
  now() { date -u +%Y-%m-%dT%H:%M:%S.%3NZ; }
  field() { printf '%s' "$line" | sed "s/.*\"$1\":\"\([^\"]*\)\".*/\1/"; }
  answered() { printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{}}}\n' "$(field request_id)"; }
  while read -r line; do
    case "$line" in
    *'"subtype":"initialize"'*) answered ;;
    *'"subtype":"interrupt"'*)
      case "$last" in
      *refuse*)
        printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":"no"}}\n' "$(field request_id)"
        continue ;;
      *ignore*) while :; do sleep 0.2; done ;;
      *deaf*) ;;
      *) answered ;;
      esac
      printf '{"type":"user","uuid":"i-%s","timestamp":"'"$(now)"'","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}\n' "$uuid" >> "$file"
      printf '{"type":"result","subtype":"error_during_execution","is_error":true,"terminal_reason":"aborted_streaming","num_turns":1,"user_message_uuids":["%s"]}\n' "$uuid" ;;
    *'"type":"user"'*)
      uuid=$(field uuid)
      last=$line
      case "$line" in *busy*)
        printf '{"type":"command_lifecycle","state":"queued","command_uuid":"%s"}\n' "$uuid"
        echo '{"type":"result","subtype":"success","is_error":false,"result":"The build is done.","num_turns":1,"origin":{"kind":"task-notification"}}'
        sleep 0.5 ;;
      esac
      printf '{"type":"command_lifecycle","state":"started","command_uuid":"%s"}\n' "$uuid"
      printf '{"type":"user","uuid":"%s","timestamp":"'"$(now)"'","message":{"role":"user","content":"%s"}}\n' "$uuid" "$(field content)" >> "$file"
      case "$line" in *wait*|*refuse*|*ignore*|*deaf*) continue ;; esac
      said="{\"type\":\"assistant\",\"uuid\":\"a-$uuid\",\"timestamp\":\"$(now)\",\"message\":{\"id\":\"msg-$uuid\",\"role\":\"assistant\",\"model\":\"m\",\"content\":[{\"type\":\"text\",\"text\":\"ok\"}],\"stop_reason\":\"end_turn\"}}"
      echo "$said" >> "$file"
      echo "$said"
      printf '{"type":"result","subtype":"success","is_error":false,"result":"ok","num_turns":1,"user_message_uuids":["%s"]}\n' "$uuid" ;;
    esac
  done ;;
esac
"##;

/// A worker set to the stream, whose conversation `c1` ran in the background.
fn worker(root: &Path) -> Arc<Worker> {
    let folder = root.join("app");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    let account = root.join("slot");
    let project = account.join("projects").join(slug_for(folder));
    std::fs::create_dir_all(&project).unwrap();
    let before = "{\"type\":\"user\",\"uuid\":\"old\"}\n";
    std::fs::write(project.join("u1.jsonl"), before).unwrap();
    let trusts = json!({ "projects": { folder: { "hasTrustDialogAccepted": true } } });
    std::fs::write(account.join(".claude.json"), trusts.to_string()).unwrap();

    let script = CLAUDE
        .replace("ROOT", root.to_str().unwrap())
        .replace("PROJECT", project.to_str().unwrap());
    let mut w = fake_worker_with(root, &script);
    let own = Arc::get_mut(&mut w).expect("nothing else holds it yet");
    own.config.connection = Way::Stream;
    own.config.config_dir_env = Some(account);
    w.with("c1", |s| {
        s.cwd = folder.into();
        s.offset = before.len() as u64;
        s.last_ts = None;
    });
    w
}

async fn send(w: &Arc<Worker>, turn: &str, text: &str) {
    send_to(w, "c1", turn, text).await;
}

async fn send_to(w: &Arc<Worker>, id: &str, turn: &str, text: &str) {
    let message = json!({ "role": "user", "content": [{ "type": "text", "text": text }] });
    let mut own = Turn::new(turn, 0);
    own.want = Some(Want::default());
    w.with(id, |s| s.turn = Some(own));
    w.run_turn(id, turn, &message, None, Want::default(), None)
        .await;
}

/// How the turn ended, as the harness is told.
async fn end_of(w: &Arc<Worker>, turn: &str) -> Value {
    for _ in 0..200 {
        let end = calls(w).into_iter().find(|(function, payload)| {
            function == "harness::turn::report"
                && payload["turn_id"] == turn
                && payload["kind"] == "completed"
        });
        if let Some((_, payload)) = end {
            return payload;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{turn} never ended: {:?}", calls(w));
}

/// Waits until the Chat knows all that `c1`'s Claude Code did.
async fn free(w: &Worker) -> Arc<super::open::Open> {
    let open = w.links.get("c1").expect("it runs");
    for _ in 0..200 {
        if open.free() {
            return open;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never free: {:?}", calls(w));
}

fn starts(root: &Path) -> Vec<String> {
    let ran = std::fs::read_to_string(root.join("calls")).unwrap();
    let starts = ran.lines().filter(|call| call.starts_with("--output"));
    starts.map(str::to_string).collect()
}

#[tokio::test]
async fn a_background_conversation_goes_on_over_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    for turn in ["t1", "t2"] {
        send(&w, turn, "bake").await;
        assert_eq!(end_of(&w, turn).await["status"], "completed");
    }
    // The same session, once its background session let go, in one process.
    assert!(root.join("stopped").exists());
    let starts = starts(&root);
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert!(starts[0].contains("--resume=u1"), "{starts:?}");
    assert!(starts[0].contains("--permission-mode auto"), "{starts:?}");
    let (way, bg) = w.with("c1", |s| (s.way, s.bg.clone())).unwrap();
    assert_eq!((way, bg), (Way::Stream, None));

    // Each answer once, though the transcript and the stream both have it.
    let answers = calls(&w).into_iter().filter(|(function, payload)| {
        function == "session::append" && payload["message"]["role"] == "assistant"
    });
    let answers: Vec<_> = answers.map(|(_, payload)| payload).collect();
    assert_eq!(answers.len(), 2, "{answers:?}");
    assert_eq!(answers[0]["message"]["content"][0]["text"], "ok");
    w.stop();
}

#[tokio::test]
async fn a_stop_ends_the_turn_and_the_next_message_goes_to_the_same_claude() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "wait").await;
    stop(&w, "t1").await;
    let began = std::time::Instant::now();
    assert_eq!(end_of(&w, "t1").await["status"], "cancelled");
    assert!(began.elapsed() < Duration::from_secs(5), "waited it out");
    send(&w, "t2", "bake").await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    assert_eq!(starts(&root).len(), 1);
    w.stop();
}

async fn stop(w: &Arc<Worker>, turn: &str) {
    let stop = json!({ "session_id": "c1", "turn_id": turn });
    assert_eq!(w.on_cancel(stop).await["cancelling"], true);
}

// Prevents: a turn the Chat calls stopped whose Claude Code works on.
#[tokio::test]
async fn a_claude_that_refuses_a_stop_ends() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "refuse").await;
    stop(&w, "t1").await;
    let began = std::time::Instant::now();
    assert_eq!(end_of(&w, "t1").await["status"], "cancelled");
    assert!(began.elapsed() < Duration::from_secs(5), "waited it out");
    send(&w, "t2", "bake").await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    assert_eq!(starts(&root).len(), 2);
    w.stop();
}

// Prevents: "Could not reach Claude Code" for the message after a Stop that
// Claude Code did not hear.
#[tokio::test]
async fn the_message_after_a_stop_nobody_heard_starts_another_claude() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "ignore").await;
    stop(&w, "t1").await;
    assert_eq!(end_of(&w, "t1").await["status"], "cancelled");
    let old = w.links.get("c1");
    assert!(old.is_none_or(|open| open.ending()));
    send(&w, "t2", "bake").await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    assert_eq!(starts(&root).len(), 2);
    w.stop();
}

// Prevents: a Claude Code killed at the next message, for a Stop it took
// without a word.
#[tokio::test]
async fn a_stop_that_worked_without_an_answer_ends_no_claude() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "deaf").await;
    stop(&w, "t1").await;
    assert_eq!(end_of(&w, "t1").await["status"], "cancelled");
    send(&w, "t2", "wait").await;
    tokio::time::sleep(Duration::from_millis(crate::cli::turns::CANCEL_GRACE_MS)).await;
    assert!(w.turn_is("c1", "t2"), "{:?}", calls(&w));
    assert!(w.links.get("c1").is_some_and(|open| !open.ending()));
    assert_eq!(starts(&root).len(), 1);
    w.stop();
}

// Prevents: a retry told as done, with no answer, because the turn before it
// ended only now.
#[tokio::test]
async fn a_late_end_is_none_of_a_turn_whose_message_is_still_to_be_sent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "wait").await;
    // A retry is not marked as a message on its way.
    let mut retry = Turn::new("t2", 0);
    retry.want = Some(Want::default());
    w.with("c1", |s| s.turn = Some(retry));
    let open = w.links.get("c1").expect("it runs");
    open.stop().await.unwrap();
    while open.at_work() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(w.turn_is("c1", "t2"), "{:?}", calls(&w));

    let message = json!({ "role": "user", "content": [{ "type": "text", "text": "bake" }] });
    w.run_turn("c1", "t2", &message, None, Want::default(), None)
        .await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    w.stop();
}

// Prevents: a message sent beside an open card dropped once the card is
// answered.
#[tokio::test]
async fn a_message_that_waited_for_a_card_goes_to_the_same_claude() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "bake").await;
    assert_eq!(end_of(&w, "t1").await["status"], "completed");
    free(&w).await;
    // As the turn that answered the card leaves it.
    w.with("c1", |s| {
        let mut turn = Turn::new("t2", 0);
        turn.prompt_seen = true;
        s.turn = Some(turn);
        s.behind = vec![waiting("with rye", "e2")];
    });
    w.behind_tick("c1").await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    let file = w.jsonl_path("c1").expect("its transcript");
    let said = std::fs::read_to_string(file).unwrap();
    assert!(said.contains("with rye"), "{said}");
    assert_eq!(starts(&root).len(), 1);
    w.stop();
}

fn waiting(text: &str, entry: &str) -> crate::cli::behind::Behind {
    let message = json!({ "role": "user", "content": text });
    serde_json::from_value(json!({ "message": message, "entry": entry })).unwrap()
}

// Prevents: a turn that ends with the answer to the first of two messages, and
// the answer to the second told as something Claude began by itself.
#[tokio::test]
async fn the_second_message_that_waited_waits_for_the_firsts_answer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "bake").await;
    assert_eq!(end_of(&w, "t1").await["status"], "completed");
    let open = free(&w).await;
    w.with("c1", |s| {
        let mut turn = Turn::new("t2", 0);
        turn.prompt_seen = true;
        s.turn = Some(turn);
        s.behind = vec![waiting("wait", "e2"), waiting("with rye", "e3")];
    });
    w.behind_tick("c1").await;
    // Read: from here on the turn could take the next.
    for _ in 0..100 {
        if w.with("c1", |s| s.turn.as_ref().is_some_and(|t| t.prompt_seen)) == Some(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        w.poll_session("c1").await;
    }
    assert!(open.at_work());
    w.behind_tick("c1").await;
    assert_eq!(w.with("c1", |s| s.behind.len()), Some(1));
    w.stop();
}

// Prevents: the turn that follows a message sent into a stopped one ended by
// that one's late end.
#[tokio::test]
async fn a_late_end_is_none_of_what_claude_does_next() {
    use super::open::News;
    use super::turns::End;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "bake").await;
    assert_eq!(end_of(&w, "t1").await["status"], "completed");
    w.with("c1", |s| {
        let mut turn = Turn::new("w1", 0);
        turn.prompt_seen = true;
        turn.wake = true;
        s.turn = Some(turn);
        s.steers.push(crate::cli::sess::Steer {
            entry_id: "e2".into(),
            turn_id: "t1".into(),
            text: Some("wait".into()),
            held: false,
        });
    });
    let open = free(&w).await;
    assert_eq!(open.say(None, "wait", || true), Ok(true));
    let late = News::Ended(Some("t1".into()), End::Stopped { by_person: true });
    w.on_news("c1", &open, vec![late]).await;
    assert!(w.turn_is("c1", "w1"), "{:?}", calls(&w));
    // What it follows failed, and Claude goes on with the message.
    let failed = |of: Option<&str>, words: &str| {
        let mut failure = super::failure::Failure::gone();
        failure.kind = super::failure::Kind::Other;
        failure.words = words.into();
        News::Ended(of.map(str::to_string), End::Failed(failure))
    };
    w.on_news("c1", &open, vec![failed(Some("t1"), "before")])
        .await;
    assert!(w.with("c1", |s| s.failure.is_none()).unwrap());
    w.on_news("c1", &open, vec![failed(None, "its own")]).await;
    assert!(w.with("c1", |s| s.failure.is_some()).unwrap());
    assert!(w.turn_is("c1", "w1"));
    open.stop().await.unwrap();
    end_of(&w, "w1").await;
    w.stop();
}

// Prevents: a conversation that says it works for ever after its Claude Code
// crashed.
#[tokio::test]
async fn a_claude_that_dies_fails_the_turn_and_the_next_message_starts_another() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "wait").await;
    w.links.get("c1").expect("it runs").end().await;
    let end = end_of(&w, "t1").await;
    assert_eq!(end["status"], "failed");
    assert_eq!(end["error_kind"], "agent_exited");
    send(&w, "t2", "bake").await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    assert_eq!(starts(&root).len(), 2);
    w.stop();
}

// Prevents: a message sent while Claude Code was at something of its own told
// as answered when that ended.
#[tokio::test]
async fn an_end_of_claude_codes_own_turn_is_none_of_a_waiting_message() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "busy").await;
    assert_eq!(end_of(&w, "t1").await["status"], "completed");
    let calls = calls(&w);
    let at = |found: fn(&(String, Value)) -> bool| calls.iter().position(found);
    let answered = at(|(function, payload)| {
        function == "session::append" && payload["message"]["role"] == "assistant"
    });
    let ended = at(|(function, payload)| {
        function == "harness::turn::report" && payload["kind"] == "completed"
    });
    assert!(answered.is_some() && answered < ended, "{calls:?}");
    w.stop();
}

/// The entries of the replies in the Chat of `id`.
fn replies(w: &Worker, id: &str) -> Vec<String> {
    let written = calls(w).into_iter().filter(|(function, payload)| {
        function == "session::append"
            && payload["session_id"] == id
            && payload["message"]["role"] == "assistant"
    });
    let entry = |(_, payload): (String, Value)| payload["entry_id"].as_str().unwrap().to_string();
    written.map(entry).collect()
}

/// `c2`, a copy of `c1` that ends with its reply `entry`, before its first turn.
async fn copied(w: &Arc<Worker>, entry: &str) {
    let request = json!({ "session_id": "c2", "from_session_id": "c1", "entry_id": entry });
    let request = serde_json::from_value(request).unwrap();
    w.on_fork(&request).await.unwrap();
    let cwd = w.with("c1", |s| s.cwd.clone()).unwrap();
    let copy = crate::cli::sess::Sess::new("c2", &cwd);
    w.world().sessions.insert("c2".into(), copy);
}

// Prevents: a copy whose Claude Code knows only the words of the conversation, or also
// what came after the reply it ends with; and the old replies written into it again.
#[tokio::test]
async fn a_copy_goes_on_in_a_copy_of_claude_codes_session() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    for turn in ["t1", "t2"] {
        send(&w, turn, "bake").await;
        end_of(&w, turn).await;
    }
    let first = replies(&w, "c1").remove(0);
    copied(&w, &first).await;
    send_to(&w, "c2", "t3", "go on").await;
    assert_eq!(end_of(&w, "t3").await["status"], "completed");

    let line = first.replacen("cc_msg-", "a-", 1);
    let start = starts(&root).pop().unwrap();
    assert!(start.contains("--resume=u1 --fork-session"), "{start}");
    let end = format!("--resume-session-at={line}");
    assert!(start.contains(&end), "{start}");
    assert_eq!(replies(&w, "c2").len(), 1, "only the new one");
    assert!(w.with("c2", |s| s.earlier.is_none()).unwrap());
    assert!(w.world().copies.is_empty());
    assert_eq!(replies(&w, "c1").len(), 2);
    let original = w.with("c1", |s| s.claude_session_id.clone()).unwrap();
    assert_eq!(original.as_deref(), Some("u1"));
    w.stop();
}

// Prevents: a copy that can't be used because Claude Code won't copy its session.
#[tokio::test]
async fn a_session_claude_code_will_not_copy_starts_with_the_messages_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let w = worker(&root);
    send(&w, "t1", "bake").await;
    end_of(&w, "t1").await;
    copied(&w, &replies(&w, "c1")[0]).await;
    w.world().copies.get_mut("c2").unwrap().up_to = "nothing".into();
    send_to(&w, "c2", "t2", "go on").await;
    assert_eq!(end_of(&w, "t2").await["status"], "completed");
    let start = starts(&root).pop().unwrap();
    assert!(start.contains("--session-id="), "{start}");
    assert!(!start.contains("--resume"), "{start}");
    let told = crate::cli::worker::tests_support::notices(&w);
    assert!(
        told.iter().any(|line| line.contains("could not copy")),
        "{told:?}"
    );
    assert!(w.with("c2", |s| s.earlier.is_some()).unwrap());
    w.stop();
}
