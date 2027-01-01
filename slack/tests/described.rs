//! A call that a person was asked about does what its line said, or nothing: the
//! line is made and the call is sent against a local stand-in for Slack.

mod support;

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use slack::WorkerConfig;
use slack::deps::Deps;
use slack::functions::Routed;
use slack::functions::chat::{
    DELETE_ID, DeleteReq, POST_ID, PostMessageReq, SCHEDULE_ID, ScheduleMessageReq, UPDATE_ID,
    UpdateReq,
};
use slack::functions::conversations::{
    CREATE_ID, CreateReq, INVITE_ID, InviteReq, SetTopicReq, TOPIC_ID,
};
use slack::functions::files::{UPLOAD_ID, UploadReq, upload};
use slack::functions::reactions::{ADD_ID, ReactionReq};
use slack::said::{Asks, Call, Description, Held, send};
use support::gate::{describe, describe_for};
use support::standin::{self, Request, Response, StandIn, deps};

/// What Slack says of each method, for a test to change.
type Slack = Arc<Mutex<Value>>;

fn acme() -> Slack {
    let person = |id: &str, name: &str| {
        json!({ "ok": true, "user": { "id": id, "team_id": "T1",
            "real_name": name, "profile": { "display_name": "", "real_name": name } } })
    };
    Arc::new(Mutex::new(json!({
        "auth.test": { "ok": true, "team": "Acme", "team_id": "T1", "user": "ada", "user_id": "U0" },
        "conversations.info": { "ok": true, "channel": { "id": "C1", "name": "general",
            "is_channel": true, "is_private": false } },
        "conversations.replies": { "ok": true, "messages": [
            { "ts": "1.2", "user": "U1", "text": "Shall we meet?" } ] },
        "users.info": person("U1", "Ben"),
        "chat.postMessage": { "ok": true, "ts": "1.9" },
        "reactions.add": { "ok": true }
    })))
}

fn method(request: &Request) -> &str {
    request.path.trim_start_matches("/api/")
}

/// A stand-in that answers from `slack`.
async fn start(slack: &Slack) -> (StandIn, Deps) {
    let slack = slack.clone();
    let standin = standin::start(move |request| {
        let answer = slack.lock().unwrap()[method(request)].clone();
        match answer {
            Value::Null => Response::json(json!({ "ok": false, "error": "missing_scope" })),
            Value::Number(status) => Response {
                status: status.as_u64().unwrap() as u16,
                headers: Vec::new(),
                body: b"<html>".to_vec(),
            },
            answer => Response::json(answer),
        }
    })
    .await;
    let deps = deps_at(&standin.origin);
    (standin, deps)
}

fn deps_at(origin: &str) -> Deps {
    let cfg = WorkerConfig {
        bot_token: String::new(),
        user_token: Some("xoxp-ada".into()),
        api_base_url: format!("{origin}/api"),
        ..WorkerConfig::default()
    };
    deps(cfg, Arc::default())
}

fn sent(standin: &StandIn, name: &str) -> Vec<Value> {
    let requests = standin.requests();
    let of_it = requests.iter().filter(|request| method(request) == name);
    of_it
        .map(|request| serde_json::from_slice(&request.body).unwrap())
        .collect()
}

async fn line<T: Asks>(deps: &Deps, id: &'static str, call: &Value) -> Description {
    let held = Held {
        arguments: call.clone(),
        within_ms: None,
    };
    describe::<Routed<T>>(deps, id, held).await
}

async fn run<T: Asks>(
    deps: &Deps,
    id: &'static str,
    method: &str,
    call: &Value,
) -> Result<Value, String> {
    let call: Call<Routed<T>> = serde_json::from_value(call.clone()).unwrap();
    let sent = send(deps, id, method, call).await;
    sent.map_err(|error| error.to_string())
}

async fn ask(deps: &Deps, call: &Value) -> String {
    line::<PostMessageReq>(deps, POST_ID, call).await.summary
}

async fn post(deps: &Deps, call: &Value) -> Result<Value, String> {
    run::<PostMessageReq>(deps, POST_ID, "chat.postMessage", call).await
}

#[tokio::test]
async fn an_answer_is_sent_as_it_was_described() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    let call = json!({ "channel": "C1", "text": "Yes", "thread_ts": "1.2" });
    let said = line::<PostMessageReq>(&deps, POST_ID, &call).await;
    assert_eq!(
        said.summary,
        r#"Slack: answer the message "Shall we meet?" by "Ben" in the channel "general", in the workspace "Acme", as "ada": "Yes""#
    );
    assert_eq!(said.account.as_deref(), Some("Acme"));
    let fields = serde_json::to_value(&said).unwrap();
    assert!(fields.get("refused").is_none(), "{fields}");
    assert!(sent(&standin, "chat.postMessage").is_empty());
    post(&deps, &call).await.unwrap();
    assert_eq!(sent(&standin, "chat.postMessage"), [call]);
}

#[tokio::test]
async fn nothing_is_sent_when_what_the_line_said_has_changed() {
    let call = json!({ "channel": "C1", "text": "Yes", "thread_ts": "1.2" });
    for (place, now, why) in [
        (
            "/conversations.info/channel/name",
            json!("everybody"),
            "another name",
        ),
        (
            "/conversations.info/channel/is_private",
            json!(true),
            "another name",
        ),
        (
            "/conversations.replies/messages/0/text",
            json!("Shall I pay?"),
            "was changed",
        ),
        (
            "/users.info/user/profile/real_name",
            json!("Bea"),
            "another name or standing",
        ),
        ("/conversations.replies", Value::Null, "can't be read again"),
        ("/conversations.info", json!(503), "can't be read again"),
    ] {
        let slack = acme();
        let (standin, deps) = start(&slack).await;
        ask(&deps, &call).await;
        *slack.lock().unwrap().pointer_mut(place).unwrap() = now;
        let error = post(&deps, &call).await.unwrap_err();
        assert!(
            error.contains("changed: nothing was sent"),
            "{place}: {error}"
        );
        assert!(error.contains(why), "{place}: {error}");
        assert!(sent(&standin, "chat.postMessage").is_empty(), "{place}");
        // The line is used up: with what is true now, a person is asked anew.
        deps.said.only_described();
        let error = post(&deps, &call).await.unwrap_err();
        assert!(error.contains("not_described"), "{place}: {error}");
    }
}

#[tokio::test]
async fn one_line_is_good_for_one_message() {
    let (standin, deps) = start(&acme()).await;
    deps.said.only_described();
    let call = json!({ "channel": "C1", "text": "Hi" });
    let refused = post(&deps, &call).await.unwrap_err();
    assert!(
        refused.contains("not_described: nothing was sent"),
        "{refused}"
    );
    ask(&deps, &call).await;
    ask(&deps, &call).await;
    // Another text, place or token was not described.
    for other in [
        json!({ "channel": "C1", "text": "Ho" }),
        json!({ "channel": "C2", "text": "Hi" }),
        json!({ "channel": "C1", "text": "Hi", "use_user_token": true }),
        json!({ "channel": "C1", "text": "Hi", "username": "Ben" }),
    ] {
        assert!(post(&deps, &other).await.is_err(), "{other}");
    }
    post(&deps, &call).await.unwrap();
    // The same call with its fields in another order.
    let same: Value = serde_json::from_str(r#"{ "text": "Hi", "channel": "C1" }"#).unwrap();
    post(&deps, &same).await.unwrap();
    assert!(post(&deps, &call).await.is_err());
    assert_eq!(sent(&standin, "chat.postMessage").len(), 2);
}

#[tokio::test]
async fn without_the_flag_a_call_runs_without_a_line() {
    let (standin, deps) = start(&acme()).await;
    let call = json!({ "channel": "general", "text": "Hi", "new_field": 1 });
    post(&deps, &call).await.unwrap();
    assert_eq!(standin.requests().len(), 1);
    assert_eq!(sent(&standin, "chat.postMessage"), [call]);
}

#[tokio::test]
async fn what_the_line_refuses_is_not_sent() {
    let (standin, deps) = start(&acme()).await;
    for call in [
        json!({ "channel": "general", "text": "Hi" }),
        json!({ "channel": "C1", "text": "Hi", "new_field": 1 }),
    ] {
        let said = line::<PostMessageReq>(&deps, POST_ID, &call).await;
        let why = said.refused.unwrap();
        assert_eq!(
            said.summary,
            format!("Slack: {POST_ID}. {why} It is refused, whatever you answer.")
        );
        let error = post(&deps, &call).await.unwrap_err();
        assert!(error.contains("refused: nothing was sent"), "{error}");
        assert!(error.ends_with(&why), "{error}");
    }
    // A field the request has no place for would be dropped without a word.
    let call = json!({ "channel": "C1", "timestamp": "1.2", "name": "tada", "full": true });
    let said = line::<ReactionReq>(&deps, ADD_ID, &call).await.summary;
    assert!(
        said.contains(r#"doesn't know the field "full": leave it out."#),
        "{said}"
    );
    let error = run::<ReactionReq>(&deps, ADD_ID, "reactions.add", &call).await;
    assert!(error.unwrap_err().contains("refused"));
    assert!(standin.requests().is_empty());
}

#[tokio::test]
async fn a_name_slack_does_not_give_is_said_and_the_call_still_goes() {
    let slack = acme();
    slack.lock().unwrap()["conversations.info"] = Value::Null;
    let (standin, deps) = start(&slack).await;
    deps.said.only_described();
    let call = json!({ "channel": "C1", "text": "Hi" });
    let line = ask(&deps, &call).await;
    assert!(
        line.contains("the conversation C1 (whose name couldn't be read)"),
        "{line}"
    );
    post(&deps, &call).await.unwrap();
    assert_eq!(sent(&standin, "chat.postMessage").len(), 1);
}

#[tokio::test]
async fn a_slow_slack_leaves_the_ids_and_names_from_before() {
    // It takes every connection and answers none.
    let quiet = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    slack::config::allow_loopback_api_base(true);
    let deps = deps_at(&format!("http://{}", quiet.local_addr().unwrap()));
    let call = json!({ "channel": "C1", "text": "Hi <@U1>" });
    let line = ask(&deps, &call).await;
    assert!(
        line.contains("the conversation C1 (whose name couldn't be read)"),
        "{line}"
    );
    assert!(
        line.contains("telling U1 (whose name couldn't be read)"),
        "{line}"
    );
    let route = Default::default();
    let creds = slack::clients::slack::credentials(&deps, "test", &route);
    let creds = creds.await.unwrap();
    let list = json!({ "channels": [{ "id": "C1", "name": "general", "is_channel": true }] });
    deps.said.names.learn(&creds, "conversations.list", &list);
    let line = ask(&deps, &call).await;
    assert!(line.contains(r#"the channel "general""#), "{line}");
    drop(quiet);
}

/// Slack alone can need longer than a gate that says nothing may wait. The stand-in blocks
/// while it takes its time, so it gets threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_gate_that_waits_longer_gets_the_name_from_a_slow_slack() {
    let slack = acme();
    let standin = standin::start(move |request| {
        if method(request) == "conversations.info" {
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        Response::json(slack.lock().unwrap()[method(request)].clone())
    })
    .await;
    let call = json!({ "channel": "C1", "text": "Hi" });
    let held = |within_ms| Held {
        arguments: call.clone(),
        within_ms,
    };
    let named = r#"the channel "general""#;
    let deps = deps_at(&standin.origin);
    let short = describe::<Routed<PostMessageReq>>(&deps, POST_ID, held(None)).await;
    assert!(!short.summary.contains(named), "{}", short.summary);

    let deps = deps_at(&standin.origin);
    deps.said.only_described();
    let long = describe::<Routed<PostMessageReq>>(&deps, POST_ID, held(Some(1_400))).await;
    assert!(long.summary.contains(named), "{}", long.summary);
    // It came after more than 300 ms and counts all the same.
    post(&deps, &call).await.unwrap();
    assert_eq!(sent(&standin, "chat.postMessage").len(), 1);
}

/// Nobody is kept waiting for a Slack that never answers, whatever the gate allows.
#[tokio::test]
async fn a_line_takes_a_second_at_most() {
    let quiet = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    slack::config::allow_loopback_api_base(true);
    let deps = deps_at(&format!("http://{}", quiet.local_addr().unwrap()));
    let held = Held {
        arguments: json!({ "channel": "C1", "text": "Hi" }),
        within_ms: Some(60_000),
    };
    let describing = describe::<Routed<PostMessageReq>>(&deps, POST_ID, held);
    let line = tokio::time::timeout(std::time::Duration::from_secs(5), describing).await;
    assert!(line.unwrap().summary.contains("the conversation C1"));
}

/// Whoever waited for it has gone on without it.
#[tokio::test]
async fn a_line_that_comes_too_late_does_not_count() {
    let (standin, deps) = start(&acme()).await;
    deps.said.only_described();
    let call = json!({ "channel": "C1", "text": "Hi" });
    let held = Held {
        arguments: call.clone(),
        within_ms: Some(0),
    };
    describe::<Routed<PostMessageReq>>(&deps, POST_ID, held).await;
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("not_described"), "{error}");
    assert!(sent(&standin, "chat.postMessage").is_empty());
}

#[tokio::test]
async fn an_answer_that_is_lost_is_not_called_a_failure() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    let call = json!({ "channel": "C1", "text": "Hi" });
    for lost in [json!(502), json!({ "ok": false, "error": "fatal_error" })] {
        slack.lock().unwrap()["chat.postMessage"] = lost;
        let error = post(&deps, &call).await.unwrap_err();
        assert!(error.contains("outcome_unknown"), "{error}");
        assert!(error.contains("slack::conversations::history"), "{error}");
    }
    let refused = json!({ "ok": false, "error": "is_archived" });
    slack.lock().unwrap()["chat.postMessage"] = refused;
    let error = post(&deps, &call).await.unwrap_err();
    assert!(
        error.contains("is_archived") && !error.contains("outcome_unknown"),
        "{error}"
    );
    // Once each: none is sent again by itself.
    assert_eq!(sent(&standin, "chat.postMessage").len(), 3);
}

#[tokio::test]
async fn a_reaction_is_about_the_message_that_was_shown() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    let call = json!({ "channel": "C1", "timestamp": "1.2", "name": "tada" });
    let said = line::<ReactionReq>(&deps, ADD_ID, &call).await.summary;
    assert!(
        said.starts_with(
            r#"Slack: put the reaction "tada" on the message "Shall we meet?" by "Ben""#
        )
    );
    run::<ReactionReq>(&deps, ADD_ID, "reactions.add", &call)
        .await
        .unwrap();
    assert_eq!(sent(&standin, "reactions.add"), std::slice::from_ref(&call));
    line::<ReactionReq>(&deps, ADD_ID, &call).await;
    slack.lock().unwrap()["conversations.replies"]["messages"][0]["text"] = json!("I quit");
    let error = run::<ReactionReq>(&deps, ADD_ID, "reactions.add", &call).await;
    assert!(error.unwrap_err().contains("was changed"));
    assert_eq!(sent(&standin, "reactions.add").len(), 1);
}

/// Nobody can tell which card got the yes, so the call has to agree with all.
#[tokio::test]
async fn a_line_that_knew_less_does_not_stand_in_for_the_one_that_was_read() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    deps.said.only_described();
    let call = json!({ "channel": "C1", "text": "Yes", "thread_ts": "1.2" });
    let message = slack.lock().unwrap()["conversations.replies"].take();
    let first = ask(&deps, &call).await;
    assert!(
        first.contains("a message (which couldn't be read)"),
        "{first}"
    );
    slack.lock().unwrap()["conversations.replies"] = message;
    let second = ask(&deps, &call).await;
    assert!(second.contains("Shall we meet?"), "{second}");
    slack.lock().unwrap()["conversations.replies"]["messages"][0]["text"] = json!("Shall I pay?");
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    // None of them is left.
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("not_described"), "{error}");
    assert!(sent(&standin, "chat.postMessage").is_empty());
}

/// Whoever made the call is told what to do instead, and nothing of what stood in it.
#[tokio::test]
async fn a_call_that_is_not_one_is_refused_without_its_words() {
    let (standin, deps) = start(&acme()).await;
    for call in [
        json!({ "text": "Hi" }),
        json!({ "channel": "C1", "text": { "launch": "plan" } }),
        json!("launch plan"),
    ] {
        let said = line::<PostMessageReq>(&deps, POST_ID, &call).await;
        let why = said.refused.unwrap();
        assert!(why.contains("the function's request schema"), "{why}");
        assert!(!why.contains("launch"), "{why}");
    }
    assert!(standin.requests().is_empty());
}

/// A line that is too long is a refusal for good only when Slack said everything in it.
#[tokio::test]
async fn a_line_that_is_too_long_is_told_as_refused_once_all_of_it_is_known() {
    let slack = acme();
    let (_standin, deps) = start(&slack).await;
    let message = {
        let mut slack = slack.lock().unwrap();
        let channel = &mut slack["conversations.info"]["channel"];
        channel["name"] = json!("c".repeat(80));
        channel["is_private"] = json!(true);
        channel["is_ext_shared"] = json!(true);
        slack["conversations.replies"].take()
    };
    let too_long = |said: &Description| {
        let line = &said.summary;
        assert!(line.contains("characters too long"), "{line}");
    };
    // The message it answers can't be read.
    let answer = json!({ "channel": "C1", "text": "word ".repeat(63), "thread_ts": "1.2" });
    let said = line::<PostMessageReq>(&deps, POST_ID, &answer).await;
    too_long(&said);
    assert_eq!(said.refused, None);
    slack.lock().unwrap()["conversations.replies"] = message;
    let said = line::<PostMessageReq>(&deps, POST_ID, &answer).await;
    too_long(&said);
    let why = said.refused.unwrap();
    assert!(why.contains("Shorten the text"), "{why}");
}

/// A name from before may be another one by now, and then the call may have a line.
#[tokio::test]
async fn a_line_that_is_too_long_with_a_slow_slack_is_not_told_as_refused() {
    // It takes every connection and answers none.
    let quiet = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    slack::config::allow_loopback_api_base(true);
    let deps = deps_at(&format!("http://{}", quiet.local_addr().unwrap()));
    let route = Default::default();
    let creds = slack::clients::slack::credentials(&deps, "test", &route);
    let creds = creds.await.unwrap();
    let info = json!({ "channel": { "id": "C1", "name": "c".repeat(80), "is_channel": true,
        "is_private": true, "is_ext_shared": true } });
    deps.said.names.learn(&creds, "conversations.info", &info);
    let call = json!({ "channel": "C1", "text": format!("{}<!channel>", "word ".repeat(63)) });
    let said = line::<PostMessageReq>(&deps, POST_ID, &call).await;
    let line = &said.summary;
    assert!(line.contains("characters too long"), "{line}");
    assert_eq!(said.refused, None);
    drop(quiet);
}

/// Anybody may have a call described, and that permits nothing and blocks nothing.
#[tokio::test]
async fn only_the_lines_of_the_gate_count() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    let held = |call: &Value| Held {
        arguments: call.clone(),
        within_ms: None,
    };
    let call = json!({ "channel": "C1", "text": "Hi" });
    let by_the_gate = ask(&deps, &call).await;
    post(&deps, &call).await.unwrap();
    for worker in [Some("other-worker"), Some("approval-gate-2"), None] {
        let asked =
            |call| describe_for::<Routed<PostMessageReq>>(worker, &deps, POST_ID, held(call));
        // The same line, and a refusal that is none for the call.
        assert_eq!(asked(&call).await.summary, by_the_gate);
        let odd = json!({ "channel": "general", "text": "Hi" });
        assert!(asked(&odd).await.summary.contains("It is refused"));
        slack.lock().unwrap()["conversations.info"]["channel"]["name"] = json!("everybody");
        post(&deps, &call).await.unwrap();
        post(&deps, &odd).await.unwrap();
        slack.lock().unwrap()["conversations.info"]["channel"]["name"] = json!("general");
    }
    assert_eq!(sent(&standin, "chat.postMessage").len(), 7);
    deps.said.only_described();
    for worker in [Some("other-worker"), None] {
        describe_for::<Routed<PostMessageReq>>(worker, &deps, POST_ID, held(&call)).await;
        let error = post(&deps, &call).await.unwrap_err();
        assert!(error.contains("not_described"), "{error}");
        assert!(
            error.contains(r#"the worker "approval-gate" asked for"#),
            "{error}"
        );
    }
    // Another name for the gate is the one that counts, and the error says so.
    deps.said.described_for("my-gate".into());
    ask(&deps, &call).await;
    let error = post(&deps, &call).await.unwrap_err();
    assert!(
        error.contains(r#"the worker "my-gate" asked for"#),
        "{error}"
    );
    describe_for::<Routed<PostMessageReq>>(Some("my-gate"), &deps, POST_ID, held(&call)).await;
    post(&deps, &call).await.unwrap();
}

/// The card that says so may be the one that gets the yes.
#[tokio::test]
async fn a_card_that_refuses_is_not_sent_on_an_older_line() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    deps.said.only_described();
    let call = json!({ "channel": "C1", "text": "word ".repeat(63), "thread_ts": "1.2" });
    // With the id alone it fits, and the person says no.
    let mut info = slack.lock().unwrap()["conversations.info"].take();
    let first = ask(&deps, &call).await;
    assert!(first.contains("conversation C1"), "{first}");
    assert!(!first.contains("refused"), "{first}");
    // With the names it has no room, and the person says yes all the same.
    info["channel"]["name"] = json!("c".repeat(80));
    info["channel"]["is_private"] = json!(true);
    info["channel"]["is_ext_shared"] = json!(true);
    slack.lock().unwrap()["conversations.info"] = info;
    let second = ask(&deps, &call).await;
    assert!(second.contains("characters too long"), "{second}");
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("refused: nothing was sent"), "{error}");
    // None of them is left.
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("not_described"), "{error}");
    assert!(sent(&standin, "chat.postMessage").is_empty());
}

/// A gate that waited longer may have shown it.
#[tokio::test]
async fn a_late_line_is_compared_with_and_never_used() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    deps.said.only_described();
    let call = json!({ "channel": "C1", "text": "Hi" });
    let mut info = slack.lock().unwrap()["conversations.info"].take();
    let first = ask(&deps, &call).await;
    assert!(first.contains("the conversation C1"), "{first}");
    let route = Default::default();
    let creds = slack::clients::slack::credentials(&deps, "test", &route);
    let creds = creds.await.unwrap();
    deps.said.names.learn(&creds, "conversations.info", &info);
    // The name is the same whether Slack's answer is there already or not.
    slack.lock().unwrap()["conversations.info"] = info.clone();
    let held = Held {
        arguments: call.clone(),
        within_ms: Some(0),
    };
    let late = describe::<Routed<PostMessageReq>>(&deps, POST_ID, held).await;
    assert!(late.summary.contains("general"), "{}", late.summary);
    info["channel"]["name"] = json!("everybody");
    slack.lock().unwrap()["conversations.info"] = info;
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    assert!(sent(&standin, "chat.postMessage").is_empty());
}

/// Slack may have posted the first part of it before.
#[tokio::test]
async fn a_long_text_that_meets_a_limit_may_have_gone_out() {
    for (long, said) in [
        (4_000, "limited: nothing was sent"),
        (4_001, "outcome_unknown"),
    ] {
        let left = Arc::new(Mutex::new(0));
        let (_standin, deps) = start_limited("chat.postMessage", 40, &left).await;
        let call = json!({ "channel": "C1", "text": "x".repeat(long) });
        ask(&deps, &call).await;
        *left.lock().unwrap() = 1;
        let error = post(&deps, &call).await.unwrap_err();
        assert!(error.contains(said), "{long}: {error}");
        // Only what surely didn't go out keeps its line.
        assert_eq!(post(&deps, &call).await.is_ok(), long == 4_000);
    }
}

/// The older card may be the one that gets the yes.
#[tokio::test]
async fn an_older_line_counts_beside_a_newer_one() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    let call = json!({ "channel": "C1", "text": "Hi" });
    ask(&deps, &call).await;
    slack.lock().unwrap()["conversations.info"]["channel"]["name"] = json!("everybody");
    let second = ask(&deps, &call).await;
    assert!(second.contains("everybody"), "{second}");
    let error = post(&deps, &call).await.unwrap_err();
    assert!(error.contains("changed"), "{error}");
    assert!(sent(&standin, "chat.postMessage").is_empty());
}

#[tokio::test]
async fn a_refusal_is_about_its_own_call_alone() {
    let (standin, deps) = start(&acme()).await;
    deps.said.only_described();
    let good = json!({ "channel": "C1", "timestamp": "1.2", "name": "tada" });
    let mut odd = good.clone();
    odd["full"] = json!(true);
    let run = async |call: &Value| run::<ReactionReq>(&deps, ADD_ID, "reactions.add", call).await;
    line::<ReactionReq>(&deps, ADD_ID, &odd).await;
    line::<ReactionReq>(&deps, ADD_ID, &good).await;
    let error = run(&odd).await.unwrap_err();
    assert!(error.contains("refused: nothing was sent"), "{error}");
    run(&good).await.unwrap();
    // A yes to the odd one is none to what is left of it.
    assert!(run(&odd).await.unwrap_err().contains("not_described"));
    assert_eq!(sent(&standin, "reactions.add"), [good]);
}

fn too_many(wait: u64) -> Response {
    Response {
        status: 429,
        headers: vec![("retry-after".into(), wait.to_string())],
        ..Response::json(json!({ "ok": false, "error": "ratelimited" }))
    }
}

/// A stand-in that takes no request for `name` while `left` says so.
async fn start_limited(name: &'static str, wait: u64, left: &Arc<Mutex<usize>>) -> (StandIn, Deps) {
    let (slack, left) = (acme(), left.clone());
    let standin = standin::start(move |request| {
        let mut left = left.lock().unwrap();
        if method(request) == name && *left > 0 {
            *left -= 1;
            return too_many(wait);
        }
        Response::json(slack.lock().unwrap()[method(request)].clone())
    })
    .await;
    let deps = deps_at(&standin.origin);
    deps.said.only_described();
    (standin, deps)
}

#[tokio::test]
async fn a_limit_of_slacks_is_no_change_and_leaves_the_line() {
    let left = Arc::new(Mutex::new(0));
    let call = json!({ "channel": "C1", "text": "Yes", "thread_ts": "1.2" });
    // A short wait is waited for, once.
    let (standin, deps) = start_limited("conversations.replies", 0, &left).await;
    ask(&deps, &call).await;
    *left.lock().unwrap() = 1;
    post(&deps, &call).await.unwrap();
    assert_eq!(sent(&standin, "chat.postMessage").len(), 1);
    // A long one is told, and so is one that Slack puts on the message itself.
    for name in ["conversations.replies", "chat.postMessage"] {
        let (standin, deps) = start_limited(name, 40, &left).await;
        ask(&deps, &call).await;
        *left.lock().unwrap() = 1;
        let error = post(&deps, &call).await.unwrap_err();
        assert!(error.contains("limited: nothing was sent"), "{error}");
        assert!(error.contains("40 seconds"), "{error}");
        let before = sent(&standin, "chat.postMessage").len();
        post(&deps, &call).await.unwrap();
        assert_eq!(sent(&standin, "chat.postMessage").len(), before + 1);
        assert!(
            post(&deps, &call)
                .await
                .unwrap_err()
                .contains("not_described")
        );
    }
}

#[tokio::test]
async fn the_message_that_was_shown_is_the_one_that_goes() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    slack.lock().unwrap()["chat.delete"] = json!({ "ok": true });
    let call = json!({ "channel": "C1", "ts": "1.2" });
    let run = || run::<DeleteReq>(&deps, DELETE_ID, "chat.delete", &call);
    line::<DeleteReq>(&deps, DELETE_ID, &call).await;
    slack.lock().unwrap()["conversations.replies"]["messages"][0]["edited"] = json!({ "ts": "2" });
    assert!(run().await.unwrap_err().contains("was changed"));
    assert!(sent(&standin, "chat.delete").is_empty());
    let said = line::<DeleteReq>(&deps, DELETE_ID, &call).await.summary;
    assert!(said.starts_with(r#"Slack: delete for good the message "Shall we meet?" by "Ben""#));
    run().await.unwrap();
    assert_eq!(sent(&standin, "chat.delete"), std::slice::from_ref(&call));
}

/// The line couldn't say that, since nobody had read the message.
#[tokio::test]
async fn an_edit_takes_no_picture_away_without_a_word() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    slack.lock().unwrap()["chat.update"] = json!({ "ok": true });
    let call = json!({ "channel": "C1", "ts": "1.2", "text": "New" });
    let run = || run::<UpdateReq>(&deps, UPDATE_ID, "chat.update", &call);
    let mut replies = slack.lock().unwrap()["conversations.replies"].take();
    let said = line::<UpdateReq>(&deps, UPDATE_ID, &call).await.summary;
    assert!(said.contains("(which couldn't be read)"), "{said}");
    replies["messages"][0]["blocks"] =
        json!([{ "type": "image", "image_url": "https://a.example/x.png" }]);
    slack.lock().unwrap()["conversations.replies"] = replies.clone();
    let error = run().await.unwrap_err();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    assert!(error.contains("pictures, buttons or other"), "{error}");
    assert!(sent(&standin, "chat.update").is_empty());
    let said = line::<UpdateReq>(&deps, UPDATE_ID, &call).await.summary;
    assert!(said.contains(", its 1 picture goes, to: "), "{said}");
    run().await.unwrap();
    assert_eq!(sent(&standin, "chat.update").len(), 1);
    // One that holds only words is changed as before.
    slack.lock().unwrap()["conversations.replies"].take();
    line::<UpdateReq>(&deps, UPDATE_ID, &call).await;
    replies["messages"][0]["blocks"] = json!([{ "type": "rich_text", "elements": [] }]);
    slack.lock().unwrap()["conversations.replies"] = replies;
    run().await.unwrap();
}

#[tokio::test]
async fn a_topic_is_written_over_only_while_it_is_the_one_that_was_shown() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    {
        let mut slack = slack.lock().unwrap();
        slack["conversations.info"]["channel"]["topic"] = json!({ "value": "Old" });
        slack["conversations.setTopic"] = json!({ "ok": true });
    }
    let call = json!({ "channel": "C1", "topic": "New" });
    let run = || run::<SetTopicReq>(&deps, TOPIC_ID, "conversations.setTopic", &call);
    let said = line::<SetTopicReq>(&deps, TOPIC_ID, &call).await.summary;
    assert!(said.ends_with(r#"in place of "Old": "New""#), "{said}");
    slack.lock().unwrap()["conversations.info"]["channel"]["topic"]["value"] = json!("Newer");
    assert!(
        run()
            .await
            .unwrap_err()
            .contains("what it writes over was changed")
    );
    line::<SetTopicReq>(&deps, TOPIC_ID, &call).await;
    run().await.unwrap();
    assert_eq!(
        sent(&standin, "conversations.setTopic"),
        std::slice::from_ref(&call)
    );
}

#[tokio::test]
async fn whoever_was_named_is_whoever_is_let_in() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    slack.lock().unwrap()["conversations.invite"] = json!({ "ok": true });
    let call = json!({ "channel": "C1", "users": "U1" });
    line::<InviteReq>(&deps, INVITE_ID, &call).await;
    slack.lock().unwrap()["users.info"]["user"]["is_restricted"] = json!(true);
    let error = run::<InviteReq>(&deps, INVITE_ID, "conversations.invite", &call).await;
    assert!(error.unwrap_err().contains("another name or standing"));
    assert!(sent(&standin, "conversations.invite").is_empty());
}

#[tokio::test]
async fn an_upload_is_checked_before_any_of_it_leaves() {
    let slack = acme();
    let (standin, deps) = start(&slack).await;
    let call = json!({ "filename": "a.txt", "content": "hello", "channel_id": "C1" });
    let held = || Held {
        arguments: call.clone(),
        within_ms: None,
    };
    let said = describe::<UploadReq>(&deps, UPLOAD_ID, held())
        .await
        .summary;
    assert!(
        said.starts_with(r#"Slack: upload the file "a.txt" (5 bytes) to the channel "general""#)
    );
    slack.lock().unwrap()["conversations.info"]["channel"]["is_ext_shared"] = json!(true);
    let call: Call<UploadReq> = serde_json::from_value(call.clone()).unwrap();
    let error = upload(&deps, call).await.unwrap_err().to_string();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    assert!(
        !standin
            .requests()
            .iter()
            .any(|request| method(request).starts_with("files."))
    );
}

/// A stand-in for the three steps of an upload; `before` runs with each request.
async fn start_uploads<F>(slack: &Slack, before: F) -> (StandIn, Deps)
where
    F: Fn(&Slack, &str) -> Option<Response> + Send + Sync + 'static,
{
    let slack = slack.clone();
    let standin = standin::start(move |request| {
        if let Some(answer) = before(&slack, method(request)) {
            return answer;
        }
        let host = request.header("host").unwrap_or_default();
        match method(request) {
            "files.getUploadURLExternal" => Response::json(json!({ "ok": true, "file_id": "F1",
                "upload_url": format!("http://{host}/upload") })),
            "/upload" => Response::bytes(b"OK".to_vec()),
            "files.completeUploadExternal" => Response::json(json!({ "ok": true })),
            name => Response::json(slack.lock().unwrap()[name].clone()),
        }
    })
    .await;
    let deps = deps_at(&standin.origin);
    deps.said.only_described();
    (standin, deps)
}

async fn uploads(deps: &Deps, call: &Value) -> Result<(), String> {
    let call: Call<UploadReq> = serde_json::from_value(call.clone()).unwrap();
    let sent = upload(deps, call).await;
    sent.map(|_| ()).map_err(|error| error.to_string())
}

async fn ask_upload(deps: &Deps, call: &Value) {
    let held = Held {
        arguments: call.clone(),
        within_ms: None,
    };
    describe::<UploadReq>(deps, UPLOAD_ID, held).await;
}

fn finished(standin: &StandIn) -> usize {
    let requests = standin.requests();
    let last = |request: &&Request| method(request) == "files.completeUploadExternal";
    requests.iter().filter(last).count()
}

/// The upload itself may take long, and only its last step shows the file.
#[tokio::test]
async fn an_upload_is_compared_again_before_anybody_sees_it() {
    let call = json!({ "filename": "a.txt", "content": "hello", "channel_id": "C1" });
    let (standin, deps) = start_uploads(&acme(), |slack, name| {
        if name == "/upload" {
            slack.lock().unwrap()["conversations.info"]["channel"]["is_ext_shared"] = json!(true);
        }
        None
    })
    .await;
    ask_upload(&deps, &call).await;
    let error = uploads(&deps, &call).await.unwrap_err();
    assert!(error.contains("changed: nothing was sent"), "{error}");
    assert_eq!(finished(&standin), 0);
}

#[tokio::test]
async fn a_limit_on_the_first_step_of_an_upload_leaves_the_line() {
    let call = json!({ "filename": "a.txt", "content": "hello", "channel_id": "C1" });
    let left = Arc::new(Mutex::new(1));
    let (standin, deps) = start_uploads(&acme(), move |_, name| {
        let mut left = left.lock().unwrap();
        if name == "files.getUploadURLExternal" && *left > 0 {
            *left -= 1;
            return Some(too_many(40));
        }
        None
    })
    .await;
    ask_upload(&deps, &call).await;
    let error = uploads(&deps, &call).await.unwrap_err();
    assert!(error.contains("limited: nothing was sent"), "{error}");
    uploads(&deps, &call).await.unwrap();
    assert_eq!(finished(&standin), 1);
    let error = uploads(&deps, &call).await.unwrap_err();
    assert!(error.contains("not_described"), "{error}");
}

#[tokio::test]
async fn a_lost_answer_says_where_to_look_for_this_very_call() {
    let slack = acme();
    let (_standin, deps) = start(&slack).await;
    slack.lock().unwrap()["chat.scheduleMessage"] = json!(502);
    let call = json!({ "channel": "C1", "text": "Hi", "post_at": 1_798_362_000 });
    let later = run::<ScheduleMessageReq>(&deps, SCHEDULE_ID, "chat.scheduleMessage", &call).await;
    let later = later.unwrap_err();
    assert!(later.contains("outcome_unknown"), "{later}");
    assert!(later.contains("slack::chat::list-scheduled"), "{later}");
    assert!(later.contains("use_user_token"), "{later}");
    // It isn't there before its time.
    assert!(!later.contains("conversations::history"), "{later}");
    assert!(!later.contains("slack::call"), "{later}");
    slack.lock().unwrap()["conversations.create"] = json!(502);
    for (private, types) in [(true, true), (false, false)] {
        let call = json!({ "name": "launch", "is_private": private });
        let made = run::<CreateReq>(&deps, CREATE_ID, "conversations.create", &call).await;
        let made = made.unwrap_err();
        assert!(made.contains("slack::conversations::list"), "{made}");
        assert_eq!(made.contains("private_channel"), types, "{made}");
    }
}
