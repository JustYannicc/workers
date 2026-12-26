//! A file that another worker handed on is sent as it was described, or not at all:
//! against local stand-ins for Slack and for storage.

mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use iii_sdk::{Caller, InvocationCtx, scope};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use slack::WorkerConfig;
use slack::deps::Deps;
use slack::functions::files::{UPLOAD_ID, UploadReq, upload};
use slack::said::handed::{Ask, Files};
use slack::said::{Call, Description, Held};
use support::gate::describe;
use support::standin::{self, Response, StandIn, deps};

const ID: &str = "0b9f7f0e-3f0c-4a55-9d3e-1c1d2f3a4b5c";

fn hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A bucket with one file in it, and what was asked of it.
struct Bucket {
    note: Value,
    bytes: Vec<u8>,
    /// Storage's own words for why it gives nothing.
    fails: Option<&'static str>,
    asked: Vec<&'static str>,
}

type Shared = Arc<Mutex<Bucket>>;

fn bucket(bytes: &[u8]) -> Shared {
    Arc::new(Mutex::new(Bucket {
        note: json!({ "v": 1, "chat": hex(b"s-1"), "filename": "plan.pdf", "mime": "text/html",
            "size": bytes.len(), "sha256": hex(bytes), "source": "attachment",
            "at": "2026-12-26T13:05:09.120Z", "new_field": true }),
        bytes: bytes.to_vec(),
        fails: None,
        asked: Vec::new(),
    }))
}

fn storage(bucket: &Shared) -> Ask {
    let bucket = bucket.clone();
    Arc::new(move |id, payload| {
        let mut bucket = bucket.lock().unwrap();
        bucket.asked.push(id);
        assert_eq!(payload["bucket"], "outgoing");
        assert_eq!(payload["key"], key());
        let answer = match (bucket.fails, id) {
            (Some(why), _) => Err(why.to_string()),
            (None, "storage::headObject") => {
                let note = URL_SAFE_NO_PAD.encode(bucket.note.to_string());
                Ok(json!({ "metadata": { "outgoing": note }, "size": bucket.bytes.len() }))
            }
            (None, "storage::getObject") => {
                let at = |field: &str| payload[field].as_u64().unwrap() as usize;
                let (start, size) = (at("offset"), bucket.bytes.len());
                match start > size {
                    // As iii's storage answers.
                    true => Err(format!(
                        r#"{{"code":"INVALID_RANGE","offset":{start},"size":{size}}}"#
                    )),
                    false => {
                        let end = (start + at("length")).min(size);
                        Ok(json!({ "body_base64": STANDARD.encode(&bucket.bytes[start..end]) }))
                    }
                }
            }
            (None, "storage::deleteObject") => Ok(json!({ "deleted": true })),
            (None, other) => panic!("{other}"),
        };
        Box::pin(async move { answer })
    })
}

fn key() -> String {
    format!("chats/{}/{ID}", hex(b"s-1"))
}

/// Slack, whose answers to the steps of an upload a test can change.
async fn slack(answers: &Arc<Mutex<BTreeMap<&'static str, Value>>>) -> StandIn {
    let answers = answers.clone();
    standin::start(move |request| {
        let host = request.header("host").unwrap_or_default();
        let name = request.path.trim_start_matches("/api/");
        if let Some(answer) = answers.lock().unwrap().get(name) {
            return Response::json(answer.clone());
        }
        Response::json(match name {
            "auth.test" => json!({ "ok": true, "team": "Acme", "team_id": "T1", "user": "ada",
                "user_id": "U0" }),
            "conversations.info" => json!({ "ok": true, "channel": { "id": "C1",
                "name": "general", "is_channel": true, "is_private": false } }),
            "files.getUploadURLExternal" => json!({ "ok": true, "file_id": "F1",
                "upload_url": format!("http://{host}/upload") }),
            _ => json!({ "ok": true }),
        })
    })
    .await
}

struct Test {
    slack: StandIn,
    answers: Arc<Mutex<BTreeMap<&'static str, Value>>>,
    bucket: Shared,
    deps: Deps,
}

async fn start(bytes: &[u8]) -> Test {
    let answers = Arc::default();
    let slack = slack(&answers).await;
    let cfg = WorkerConfig {
        bot_token: String::new(),
        user_token: Some("xoxp-ada".into()),
        api_base_url: format!("{}/api", slack.origin),
        ..WorkerConfig::default()
    };
    let deps = deps(cfg, Arc::default());
    let bucket = bucket(bytes);
    let files = Files::new("outgoing".into(), storage(&bucket));
    assert!(deps.files.set(files).is_ok());
    deps.said.only_described();
    Test {
        slack,
        answers,
        bucket,
        deps,
    }
}

fn call_of(bytes: &[u8]) -> Value {
    json!({ "filename": "plan.pdf", "channel_id": "C1",
        "file": { "key": key(), "sha256": hex(bytes), "size": bytes.len() } })
}

/// What the engine says of a call that `worker` makes in a chat.
fn from(worker: &str, session: Option<&str>) -> InvocationCtx {
    InvocationCtx {
        function_id: UPLOAD_ID.into(),
        invocation_id: "i-1".into(),
        caller: Some(Caller {
            worker_name: Some(worker.into()),
            ..Caller::default()
        }),
        activation: None,
        observe_depth: 0,
        metadata: session.map(|session| json!({ "__harness_session": session })),
        traceparent: None,
        baggage: None,
    }
}

impl Test {
    async fn ask(&self, call: &Value) -> Description {
        let held = Held {
            arguments: call.clone(),
            within_ms: None,
        };
        describe::<UploadReq>(&self.deps, UPLOAD_ID, held).await
    }

    async fn send_as(&self, call: &Value, by: InvocationCtx) -> Result<(), String> {
        let call: Call<UploadReq> = serde_json::from_value(call.clone()).unwrap();
        let sent = scope(by, upload(&self.deps, call)).await;
        sent.map(|_| ()).map_err(|error| error.to_string())
    }

    async fn send(&self, call: &Value) -> Result<(), String> {
        self.send_as(call, from("harness", Some("s-1"))).await
    }

    /// How often Slack was asked for the step `name`.
    fn steps(&self, name: &str) -> usize {
        let requests = self.slack.requests();
        requests
            .iter()
            .filter(|request| request.path == name)
            .count()
    }

    fn is_deleted(&self) -> bool {
        let bucket = self.bucket.lock().unwrap();
        bucket.asked.contains(&"storage::deleteObject")
    }
}

const PLAN: &[u8] = b"%PDF-1.7 the plan";
const LAST: &str = "/api/files.completeUploadExternal";

#[tokio::test]
async fn a_file_is_sent_as_it_was_described_and_then_deleted() {
    let test = start(PLAN).await;
    let call = call_of(PLAN);
    let said = test.ask(&call).await;
    assert_eq!(
        said.summary,
        r#"Slack: upload the file "plan.pdf" (a PDF, 17 bytes, attached 2026-12-26 13:05 UTC) to the channel "general", in the workspace "Acme", as "ada""#
    );
    assert_eq!(said.refused, None);
    test.send(&call).await.unwrap();
    let requests = test.slack.requests();
    let upload = requests.iter().find(|request| request.path == "/upload");
    let body = &upload.unwrap().body;
    assert!(body.windows(PLAN.len()).any(|part| part == PLAN));
    assert_eq!(test.steps(LAST), 1);
    assert!(test.is_deleted());
    // One line is good for one upload.
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("not_described"), "{error}");
}

#[tokio::test]
async fn a_picture_and_a_download_say_of_which_page() {
    let test = start(PLAN).await;
    for (source, said) in [
        (
            "screenshot",
            r#"a picture of "example.com/pricing", 2026-12-26 13:05 UTC, not shown here)"#,
        ),
        ("download", r#"downloaded from "example.com/pricing", 2026"#),
    ] {
        {
            let mut bucket = test.bucket.lock().unwrap();
            bucket.note["source"] = json!(source);
            bucket.note["page"] = json!("example.com/pricing");
        }
        let line = test.ask(&call_of(PLAN)).await.summary;
        assert!(line.contains(said), "{line}");
    }
}

/// A key that somebody learned is no use in another chat.
#[tokio::test]
async fn only_the_chat_of_a_file_sends_it() {
    let test = start(PLAN).await;
    let call = call_of(PLAN);
    test.ask(&call).await;
    for by in [
        from("harness", Some("s-2")),
        from("harness", Some("")),
        from("harness", None),
        from("other-worker", Some("s-1")),
        InvocationCtx {
            caller: None,
            ..from("harness", Some("s-1"))
        },
    ] {
        let error = test.send_as(&call, by).await.unwrap_err();
        assert!(error.contains("belongs to another chat"), "{error}");
    }
    assert_eq!(test.steps("/upload"), 0);
    test.send(&call).await.unwrap();
}

#[tokio::test]
async fn a_file_that_is_not_the_one_of_its_note_is_refused_before_anybody_is_asked() {
    for (field, value, why) in [
        ("sha256", json!(hex(b"other")), "doesn't match the file"),
        ("size", json!(18), "doesn't match the file"),
        ("filename", json!("plan.exe"), "doesn't match the file"),
        ("v", json!(2), "isn't a file from outgoing::put"),
        ("source", json!("else"), "isn't a file from outgoing::put"),
        (
            "chat",
            json!(hex(b"s-2")),
            "isn't a file from outgoing::put",
        ),
        ("at", json!("lately"), "isn't a file from outgoing::put"),
        // Without the page it is of.
        (
            "source",
            json!("screenshot"),
            "isn't a file from outgoing::put",
        ),
        (
            "source",
            json!("download"),
            "isn't a file from outgoing::put",
        ),
    ] {
        let test = start(PLAN).await;
        test.bucket.lock().unwrap().note[field] = value;
        let call = call_of(PLAN);
        let said = test.ask(&call).await;
        assert!(said.refused.as_ref().unwrap().contains(why), "{field}");
        assert!(said.summary.ends_with("whatever you answer."), "{field}");
        let error = test.send(&call).await.unwrap_err();
        assert!(error.contains("refused: nothing was sent"), "{error}");
        assert_eq!(test.steps("/upload"), 0);
        assert!(!test.is_deleted());
    }
}

#[tokio::test]
async fn a_file_that_was_swapped_after_the_line_is_not_sent() {
    let test = start(PLAN).await;
    let call = call_of(PLAN);
    test.ask(&call).await;
    test.bucket.lock().unwrap().bytes = b"%PDF-1.7 the PLAN".to_vec();
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("changed after it was handed on"), "{error}");
    // Its note says another time now: the line said the old one.
    let test = start(PLAN).await;
    test.ask(&call).await;
    test.bucket.lock().unwrap().note["at"] = json!("2026-12-27T13:05:09Z");
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    assert_eq!(test.steps("/upload"), 0);
}

/// It can never be sent, so nobody is asked about it.
#[tokio::test]
async fn a_file_that_became_shorter_is_refused() {
    let bytes = [PLAN, &[b'x'; 2_000_000]].concat();
    for left in [0, 100, 1_900_000] {
        let test = start(&bytes).await;
        test.bucket.lock().unwrap().bytes.truncate(left);
        let said = test.ask(&call_of(&bytes)).await;
        let why = said.refused.unwrap();
        assert!(why.contains("changed after it was handed on"), "{why}");
    }
}

/// The two ends of a large file can say something else than all of it.
#[tokio::test]
async fn a_large_file_is_what_the_line_said_as_a_whole_too() {
    let mut text = "a line of a log\n".repeat(200_000).into_bytes();
    let filename = "build.log";
    let named = |bytes: &[u8]| {
        let mut call = call_of(bytes);
        call["filename"] = json!(filename);
        call
    };
    let test = start(&text).await;
    test.bucket.lock().unwrap().note["filename"] = json!(filename);
    let call = named(&text);
    let line = test.ask(&call).await.summary;
    assert!(
        line.contains("(plain text, 3.2 MB (3,200,000 bytes),"),
        "{line}"
    );
    test.send(&call).await.unwrap();
    text[1_600_000] = 0;
    let test = start(&text).await;
    test.bucket.lock().unwrap().note["filename"] = json!(filename);
    let call = named(&text);
    let line = test.ask(&call).await.summary;
    assert!(line.contains("(plain text, "), "{line}");
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("another kind than the line said"), "{error}");
    assert_eq!(test.steps("/upload"), 0);
    // Now that it is known, the next line says it, and that yes counts.
    let line = test.ask(&call).await.summary;
    assert!(line.contains("(not recognised as plain text, "), "{line}");
    test.send(&call).await.unwrap();
}

/// Nothing in the call says what the file is, so nobody said yes to it.
#[tokio::test]
async fn a_yes_to_a_file_that_nobody_could_look_at_sends_nothing() {
    let test = start(PLAN).await;
    let call = call_of(PLAN);
    let away = "remote error: UNKNOWN_BUCKET outgoing";
    test.bucket.lock().unwrap().fails = Some(away);
    let said = test.ask(&call).await;
    assert!(said.summary.contains("(17 bytes, couldn't be looked at)"));
    assert_eq!(said.refused, None);
    test.bucket.lock().unwrap().fails = None;
    // Beside another line that has the facts it may still be the one with the yes.
    let said = test.ask(&call).await;
    assert!(said.summary.contains("(a PDF, 17 bytes, attached"));
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    assert!(error.contains("nobody could look at the file"), "{error}");
    // Both are used up.
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("not_described"), "{error}");
    assert_eq!(test.steps("/upload"), 0);
    // By itself it sends nothing either.
    let test = start(PLAN).await;
    test.bucket.lock().unwrap().fails = Some(away);
    test.ask(&call).await;
    test.bucket.lock().unwrap().fails = None;
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("nobody could look at the file"), "{error}");
    assert_eq!(test.steps("/upload"), 0);
    // The next line has them.
    let said = test.ask(&call).await;
    assert!(said.summary.contains("(a PDF, 17 bytes, attached"));
    test.send(&call).await.unwrap();
}

#[tokio::test]
async fn a_storage_that_is_away_costs_nobody_a_yes() {
    let test = start(PLAN).await;
    let call = call_of(PLAN);
    let line = test.ask(&call).await.summary;
    let away = "remote error: UNKNOWN_BUCKET outgoing";
    test.bucket.lock().unwrap().fails = Some(away);
    // What is known of the file from before is in the line all the same.
    assert_eq!(test.ask(&call).await.summary, line);
    let error = test.send(&call).await.unwrap_err();
    assert!(error.contains("unavailable: nothing was sent"), "{error}");
    assert!(!error.contains("BUCKET"), "{error}");
    test.bucket.lock().unwrap().fails = None;
    test.send(&call).await.unwrap();
    // One that is gone for good is refused at once.
    test.bucket.lock().unwrap().fails = Some(r#"{"code":"OBJECT_NOT_FOUND"}"#);
    let said = test.ask(&call).await;
    assert!(said.refused.unwrap().contains("The file is gone."));
}

/// The file needs no token, so its facts don't wait for one.
#[tokio::test]
async fn a_token_that_is_missing_hides_nothing_of_the_file() {
    let test = start(PLAN).await;
    let mut cfg = (*test.deps.cfg().await).clone();
    cfg.user_token = Some("secret://NOWHERE".into());
    *test.deps.config.write().await = Arc::new(cfg);
    let line = test.ask(&call_of(PLAN)).await.summary;
    assert!(
        line.contains("(a PDF, 17 bytes, attached 2026-12-26"),
        "{line}"
    );
    assert!(line.contains("couldn't be read"), "{line}");
}

/// A picture is named by its page and its time.
#[tokio::test]
async fn a_picture_has_room_in_a_shared_channel() {
    let picture = b"\xff\xd8\xff\xe0 made up";
    let test = start(picture).await;
    let host = "accounts.example.com";
    let name = format!("{host} 2026-12-26T13-05-09Z.jpg");
    {
        let mut bucket = test.bucket.lock().unwrap();
        bucket.note["source"] = json!("screenshot");
        bucket.note["page"] = json!(format!("{host}/a/page"));
        bucket.note["filename"] = json!(name);
    }
    let channel = json!({ "ok": true, "channel": { "id": "C1", "name": "partner-team",
        "is_channel": true, "is_private": true, "is_ext_shared": true } });
    let method = "conversations.info";
    test.answers.lock().unwrap().insert(method, channel);
    let mut call = call_of(picture);
    call["filename"] = json!(name);
    let line = test.ask(&call).await.summary;
    assert!(line.contains(&name), "{line}");
    assert!(
        line.contains("(a JPEG picture, 12 bytes, of that page, not shown here)"),
        "{line}"
    );
}

/// The agent can try again.
#[tokio::test]
async fn a_file_stays_until_slack_has_it() {
    let test = start(PLAN).await;
    let call = call_of(PLAN);
    test.ask(&call).await;
    let refused = json!({ "ok": false, "error": "not_in_channel" });
    let name = "files.completeUploadExternal";
    test.answers.lock().unwrap().insert(name, refused);
    assert!(test.send(&call).await.is_err());
    assert!(!test.is_deleted());
    test.answers.lock().unwrap().clear();
    test.ask(&call).await;
    test.send(&call).await.unwrap();
    assert!(test.is_deleted());
}

#[tokio::test]
async fn without_a_bucket_no_file_is_taken() {
    let deps = deps(WorkerConfig::default(), Arc::default());
    let held = Held {
        arguments: call_of(PLAN),
        within_ms: None,
    };
    let said = describe::<UploadReq>(&deps, UPLOAD_ID, held).await;
    let why = said.refused.unwrap();
    assert!(why.contains("give content or content_base64"), "{why}");
}
