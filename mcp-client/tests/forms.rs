//! Tool calls that wait for a person, against a stateless 2026-07-28 server
//! that asks as Google's Workspace servers document it.

mod support;

use std::sync::Arc;
use std::time::Duration;

use mcp_client::forms::{AnswerRequest, AnswerResponse, FormOutcome, MAX_OPEN, MAX_ROUNDS};
use mcp_client::host::FormChange;
use mcp_client::server::{Manager, State, Timings};
use serde_json::{Value, json};
use support::as_mock::{AsMock, oauth, sign_in};
use support::mcp_mock::{McpMock, approval_form, input_required};
use support::{
    FakeHost, WAIT, apply, connect, connect_with, eventually, fast_timings, server, tool,
};

const SEND: &str = "mcp::srv::send_message";

fn open(mock: &McpMock) -> Value {
    json!({"mcpServers": {"srv": {"type": "http", "url": mock.url()}}})
}

fn keyed(mock: &McpMock) -> Value {
    json!({"mcpServers": {"srv": {"type": "http", "url": mock.url(),
        "auth": {"type": "bearer", "token": "secret://K"}}}})
}

fn arguments() -> Value {
    json!({"to": "dana@example.com", "body": "private words", "nested": {"a": [1, null]}})
}

async fn google() -> McpMock {
    let mock = McpMock::start().await;
    mock.stateless().await;
    mock.needs_approval("send_message").await;
    mock.tools(json!([tool("send_message")])).await;
    let sent = json!({"resultType": "complete", "content": [{"type": "text", "text": "sent"}]});
    mock.on_call("send_message", sent).await;
    mock
}

async fn settle(m: &Arc<Manager>, state: State) {
    let reached = m.wait_for("srv", state, WAIT).await;
    assert!(reached, "{}", server(m, "srv").await);
}

async fn ready_with(timings: Timings) -> (McpMock, Arc<FakeHost>, Arc<Manager>) {
    let mock = google().await;
    let host = FakeHost::new();
    host.set_secret("secret://K", "k1");
    let m = connect_with(&host, keyed(&mock), timings).await;
    settle(&m, State::Ready).await;
    (mock, host, m)
}

async fn ready() -> (McpMock, Arc<FakeHost>, Arc<Manager>) {
    ready_with(fast_timings()).await
}

/// Calls the tool, which must not look done; the id of the form it opened.
async fn ask(host: &FakeHost, m: &Manager) -> String {
    let waits = host.call(SEND, arguments()).await.unwrap_err();
    assert!(
        waits.starts_with("waiting_for_person: nothing was done yet"),
        "{waits}"
    );
    assert!(waits.contains("Do not call"), "{waits}");
    m.forms().forms.last().unwrap().id.clone()
}

fn answer(id: &str, action: &str, content: Value) -> AnswerRequest {
    serde_json::from_value(json!({"id": id, "action": action, "content": content})).unwrap()
}

fn allow(id: &str) -> AnswerRequest {
    let choice = json!({"approval_choice": {"approval_choice": "ALLOW_ONCE"}});
    answer(id, "accept", choice)
}

fn outcome(answered: &Result<AnswerResponse, String>) -> FormOutcome {
    answered.as_ref().unwrap().outcome
}

async fn calls(mock: &McpMock) -> Vec<Value> {
    let sent = mock.requests("tools/call").await;
    sent.into_iter().map(|b| b["params"].clone()).collect()
}

#[tokio::test]
async fn an_approval_repeats_the_call_once_with_the_same_arguments_and_state() {
    let (mock, host, m) = ready().await;
    let id = ask(&host, &m).await;
    let form = &json!(m.forms())["forms"][0];
    assert_eq!(
        (&form["server"], &form["tool"]),
        (&json!("srv"), &json!("send_message"))
    );
    let field = &form["parts"][0]["fields"][0];
    assert_eq!(field["label"], "Allow iii-mcp-client to use this tool?");
    assert_eq!(
        field["options"][0],
        json!({"value": "ALLOW_ONCE", "label": "Allow once"})
    );

    let done = m.answer_form(allow(&id)).await.unwrap();
    assert_eq!(done.outcome, FormOutcome::Done);
    assert_eq!(done.result.unwrap()["content"][0]["text"], "sent");
    let sent = calls(&mock).await;
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["arguments"], arguments());
    assert_eq!(sent[1]["arguments"], sent[0]["arguments"]);
    assert!(sent[0].get("requestState").is_none() && sent[0].get("inputResponses").is_none());
    let state: Value = serde_json::from_str(sent[1]["requestState"].as_str().unwrap()).unwrap();
    assert_eq!(state["requestBinding"], arguments());
    assert_eq!(
        sent[1]["inputResponses"],
        json!({"approval_choice": {"action": "accept", "content": {"approval_choice": "ALLOW_ONCE"}}})
    );
    let caps = &sent[1]["_meta"]["io.modelcontextprotocol/clientCapabilities"];
    assert_eq!(caps["elicitation"], json!({"form": {}}));
    let headers = mock.headers_of("tools/call").await;
    assert!(
        headers
            .iter()
            .all(|h| h["mcp-protocol-version"] == "2026-07-28")
    );
    assert!(m.forms().forms.is_empty());

    let changes: Vec<FormChange> = host.form_events().iter().map(|e| e.change).collect();
    assert_eq!(changes, [FormChange::Opened, FormChange::Settled]);
    assert_eq!(
        json!(host.form_events()[0]),
        json!({"id": id, "server": "srv", "tool": "send_message", "change": "opened"})
    );
    assert!(host.told().is_empty(), "the call came from no chat");
}

#[tokio::test]
async fn a_decline_reaches_the_server_and_the_tool_does_not_run() {
    let (mock, host, m) = ready().await;
    for action in ["decline", "cancel"] {
        let id = ask(&host, &m).await;
        let declined = m.answer_form(answer(&id, action, json!({}))).await.unwrap();
        assert_eq!(declined.outcome, FormOutcome::Failed);
        assert!(declined.message.unwrap().contains("The user declined"));
        let sent = calls(&mock).await.pop().unwrap();
        assert_eq!(
            sent["inputResponses"],
            json!({"approval_choice": {"action": action}})
        );
    }
}

#[tokio::test]
async fn two_answers_at_once_send_one_call() {
    let (mock, host, m) = ready().await;
    let id = ask(&host, &m).await;
    let (a, b) = tokio::join!(m.answer_form(allow(&id)), m.answer_form(allow(&id)));
    assert_eq!([&a, &b].iter().filter(|r| r.is_ok()).count(), 1);
    let refused = a.err().or(b.err()).unwrap();
    assert!(refused.contains("not open any more"), "{refused}");
    assert!(m.answer_form(allow(&id)).await.is_err());
    assert_eq!(calls(&mock).await.len(), 2);
}

#[tokio::test]
async fn values_the_form_does_not_take_leave_it_open() {
    let (mock, host, m) = ready().await;
    let id = ask(&host, &m).await;
    for bad in [
        json!({}),
        json!({"approval_choice": {}}),
        json!({"approval_choice": {"approval_choice": "ALLOW"}}),
        json!({"approval_choice": {"approval_choice": "ALLOW_ONCE", "x": 1}}),
        json!({"other": {}}),
    ] {
        let error = m.answer_form(answer(&id, "accept", bad)).await.unwrap_err();
        assert!(error.starts_with("invalid_argument: "), "{error}");
    }
    assert_eq!(calls(&mock).await.len(), 1);
    assert_eq!(outcome(&m.answer_form(allow(&id)).await), FormOutcome::Done);
}

#[tokio::test]
async fn a_form_expires() {
    let form = Duration::from_millis(200);
    let (mock, host, m) = ready_with(Timings {
        form,
        ..fast_timings()
    })
    .await;
    let id = ask(&host, &m).await;
    eventually("the form expires", || async { m.forms().forms.is_empty() }).await;
    assert!(m.answer_form(allow(&id)).await.is_err());
    assert_eq!(calls(&mock).await.len(), 1);
    assert_eq!(
        host.form_events().last().unwrap().change,
        FormChange::Settled
    );
}

#[tokio::test]
async fn a_changed_entry_or_secret_drops_the_form_and_a_reconnect_keeps_it() {
    let (mock, host, m) = ready().await;
    let id = ask(&host, &m).await;
    m.reconnect("srv").await.unwrap();
    settle(&m, State::Ready).await;
    assert_eq!(outcome(&m.answer_form(allow(&id)).await), FormOutcome::Done);

    let id = ask(&host, &m).await;
    host.set_secret("secret://K", "k2");
    m.reconnect("srv").await.unwrap();
    settle(&m, State::Ready).await;
    assert!(m.answer_form(allow(&id)).await.is_err(), "another key");

    let id = ask(&host, &m).await;
    let mut changed = keyed(&mock);
    changed["mcpServers"]["srv"]["headers"] = json!({"X-Workspace": "other"});
    let before = calls(&mock).await.len();
    apply(&m, changed).await;
    settle(&m, State::Ready).await;
    assert!(m.answer_form(allow(&id)).await.is_err(), "another entry");

    let id = ask(&host, &m).await;
    apply(&m, json!({"mcpServers": {}})).await;
    assert!(m.answer_form(allow(&id)).await.is_err(), "removed");
    assert_eq!(calls(&mock).await.len(), before + 1);
}

#[tokio::test]
async fn signing_out_or_in_again_drops_the_form() {
    let mock = google().await;
    let as_mock = AsMock::start(&mock).await;
    let host = FakeHost::new();
    let m = connect(&host, oauth(&mock, json!({"type": "oauth"}))).await;
    settle(&m, State::NeedsLogin).await;
    sign_in(&m, &as_mock).await;

    let id = ask(&host, &m).await;
    m.sign_out("srv").await.unwrap();
    assert!(m.answer_form(allow(&id)).await.is_err(), "signed out");
    sign_in(&m, &as_mock).await;
    assert!(m.answer_form(allow(&id)).await.is_err(), "a new sign-in");

    let id = ask(&host, &m).await;
    sign_in(&m, &as_mock).await;
    assert!(
        m.answer_form(allow(&id)).await.is_err(),
        "signed in over it"
    );
    assert_eq!(calls(&mock).await.len(), 2, "no answer was sent");

    // The session of the last sign-in asks and answers as before.
    let id = ask(&host, &m).await;
    assert_eq!(outcome(&m.answer_form(allow(&id)).await), FormOutcome::Done);
}

#[tokio::test]
async fn a_disconnected_server_keeps_the_form_for_later_but_takes_a_decline() {
    let (mock, host, m) = ready().await;
    let id = ask(&host, &m).await;
    mock.http_status("tools/list", 503, &[]).await;
    mock.http_status("server/discover", 503, &[]).await;
    m.reconnect("srv").await.unwrap();
    settle(&m, State::Unavailable).await;
    let refused = m.answer_form(allow(&id)).await.unwrap_err();
    assert!(refused.contains("stays open"), "{refused}");
    assert_eq!(m.forms().forms.len(), 1);
    let declined = m.answer_form(answer(&id, "decline", json!({}))).await;
    assert_eq!(outcome(&declined), FormOutcome::Failed);
    assert!(m.forms().forms.is_empty());
    assert_eq!(calls(&mock).await.len(), 1);
}

#[tokio::test]
async fn a_legacy_server_gets_the_same_requests_as_before_after_one_probe() {
    let mock = McpMock::start().await;
    mock.tools(json!([tool("send_message")])).await;
    mock.on_call_error(
        "send_message",
        -32021,
        "This action requires user confirmation",
    )
    .await;
    let host = FakeHost::new();
    let m = connect(&host, open(&mock)).await;
    settle(&m, State::Ready).await;
    mock.wait_for_get_stream().await;
    let received = mock.server().received_requests().await.unwrap();
    let methods: Vec<String> = received
        .iter()
        .filter(|r| r.method.as_str() == "POST")
        .map(|r| serde_json::from_slice::<Value>(&r.body).unwrap())
        .map(|b| b["method"].as_str().unwrap().to_string())
        .collect();
    let expected = [
        "server/discover",
        "initialize",
        "notifications/initialized",
        "tools/list",
    ];
    assert_eq!(methods, expected);
    let init = &mock.requests("initialize").await[0]["params"];
    assert_eq!(init["protocolVersion"], "2025-11-25");
    assert!(init["capabilities"].get("elicitation").is_none(), "{init}");
    assert!(!mock.headers_of("initialize").await[0].contains_key("mcp-protocol-version"));
    assert_eq!(server(&m, "srv").await["protocol_version"], "2025-11-25");

    let refused = host.call(SEND, json!({})).await.unwrap_err();
    assert!(
        refused.contains("-32021") && refused.contains("2026-07-28"),
        "{refused}"
    );
    assert!(m.forms().forms.is_empty());
}

#[tokio::test]
async fn a_server_silent_on_the_probe_connects_after_it_and_is_asked_once() {
    let mock = McpMock::start().await;
    mock.tools(json!([tool("send_message")])).await;
    mock.delay("server/discover", Duration::from_secs(30)).await;
    let host = FakeHost::new();
    let discover = Duration::from_millis(100);
    let m = connect_with(
        &host,
        open(&mock),
        Timings {
            discover,
            ..fast_timings()
        },
    )
    .await;
    settle(&m, State::Ready).await;
    // An outage reconnects without waiting for the probe again.
    mock.http_status("tools/call", 503, &[]).await;
    assert!(host.call(SEND, json!({})).await.is_err());
    eventually("a second session", || async {
        mock.requests("initialize").await.len() == 2
    })
    .await;
    settle(&m, State::Ready).await;
    assert_eq!(mock.requests("server/discover").await.len(), 1);
}

#[tokio::test]
async fn an_outage_of_a_2026_server_is_an_outage_and_not_a_legacy_server() {
    let (mock, host, m) = ready().await;
    mock.http_status("server/discover", 503, &[]).await;
    mock.http_status("tools/call", 503, &[]).await;
    assert!(host.call(SEND, json!({})).await.is_err());
    settle(&m, State::Unavailable).await;
    eventually("tried again", || async {
        mock.requests("server/discover").await.len() >= 3
    })
    .await;
    mock.clear_http_status().await;
    settle(&m, State::Ready).await;
    assert!(mock.requests("initialize").await.is_empty());
    ask(&host, &m).await;
}

#[tokio::test]
async fn an_open_2026_server_that_refuses_a_key_is_auth_failed() {
    let mock = google().await;
    mock.require_bearer("other").await;
    let host = FakeHost::new();
    host.set_secret("secret://K", "k1");
    let m = connect(&host, keyed(&mock)).await;
    settle(&m, State::AuthFailed).await;
    assert_eq!(
        server(&m, "srv").await["error"]["code"],
        "credential_rejected"
    );
}

#[tokio::test]
async fn a_second_form_is_a_new_question_and_the_rounds_end() {
    let (mock, host, m) = ready().await;
    let text = json!({"details": {"method": "elicitation/create", "params": {
        "message": "Which folder?", "requestedSchema": {
            "type": "object", "properties": {"name": {"type": "string"}}}}}});
    let first = ask(&host, &m).await;
    mock.on_next_call("send_message", input_required(text, "state-2"))
        .await;
    assert_eq!(
        outcome(&m.answer_form(allow(&first)).await),
        FormOutcome::AskedAgain
    );
    let second = m.forms().forms[0].clone();
    assert_ne!(second.id, first);
    assert_eq!(second.parts[0].message, "Which folder?");
    let named = answer(&second.id, "accept", json!({"details": {"name": "Inbox"}}));
    let ended = json!({"content": [{"type": "text", "text": "moved"}]});
    mock.on_next_call("send_message", ended).await;
    assert_eq!(outcome(&m.answer_form(named).await), FormOutcome::Done);
    let last = calls(&mock).await.pop().unwrap();
    assert_eq!(last["requestState"], "state-2");
    assert_eq!(last["arguments"], arguments());
    assert_eq!(
        last["inputResponses"]["details"]["content"],
        json!({"name": "Inbox"})
    );

    let mut id = ask(&host, &m).await;
    for round in 2..=MAX_ROUNDS + 1 {
        let again = input_required(approval_form(), &format!("s{round}"));
        mock.on_next_call("send_message", again).await;
        let answered = m.answer_form(allow(&id)).await.unwrap();
        if round > MAX_ROUNDS {
            assert_eq!(answered.outcome, FormOutcome::Failed);
            assert!(answered.message.unwrap().contains("more than 5 forms"));
        } else {
            assert_eq!(answered.outcome, FormOutcome::AskedAgain);
            id = m.forms().forms[0].id.clone();
        }
    }
    assert!(m.forms().forms.is_empty());
}

#[tokio::test]
async fn a_state_without_a_question_opens_no_form() {
    let (mock, host, m) = ready().await;
    let state_only = json!({"resultType": "input_required", "requestState": "later"});
    mock.on_next_call("send_message", state_only.clone()).await;
    let refused = host.call(SEND, arguments()).await.unwrap_err();
    assert_eq!(
        refused,
        "nothing was done: the server asked for the call to be repeated later"
    );
    assert!(m.forms().forms.is_empty());
    assert_eq!(calls(&mock).await.len(), 1, "not repeated by itself");

    // As the answer to an answered form: said, and not repeated either.
    let id = ask(&host, &m).await;
    mock.on_next_call("send_message", state_only).await;
    let answered = m.answer_form(allow(&id)).await.unwrap();
    assert_eq!(answered.outcome, FormOutcome::Failed);
    assert!(answered.message.unwrap().contains("repeated later"));
    assert!(m.forms().forms.is_empty());
    assert_eq!(calls(&mock).await.len(), 3);
}

#[tokio::test]
async fn a_form_of_another_kind_is_refused() {
    let (mock, host, m) = ready().await;
    let url = json!({"p": {"method": "elicitation/create", "params": {
        "mode": "url", "message": "Open this", "url": "https://x.example"}}});
    mock.on_next_call("send_message", input_required(url, "s"))
        .await;
    let refused = host.call(SEND, arguments()).await.unwrap_err();
    assert!(refused.contains("a web page to be opened"), "{refused}");
    // A field no protocol version knows: rmcp cannot read the answer at all.
    let odd = json!({"p": {"method": "elicitation/create", "params": {"message": "m",
        "requestedSchema": {"type": "object", "properties": {"x": {"type": "object"}}}}}});
    mock.on_next_call("send_message", input_required(odd, "s"))
        .await;
    let refused = host.call(SEND, arguments()).await.unwrap_err();
    assert!(refused.contains("this client cannot read"), "{refused}");
    assert!(m.forms().forms.is_empty());
    settle(&m, State::Ready).await;
}

#[tokio::test]
async fn an_answer_without_a_reply_is_unknown_and_never_sent_again() {
    let (mock, host, m) = ready().await;
    let id = ask(&host, &m).await;
    mock.delay("tools/call", Duration::from_secs(30)).await;
    let answered = m.answer_form(allow(&id)).await.unwrap();
    assert_eq!(answered.outcome, FormOutcome::Unknown);
    assert!(answered.message.unwrap().contains("outcome unknown"));
    mock.delay("tools/call", Duration::ZERO).await;
    assert!(m.answer_form(allow(&id)).await.is_err());

    let id = ask(&host, &m).await;
    mock.http_status("tools/call", 503, &[]).await;
    let answered = m.answer_form(allow(&id)).await.unwrap();
    assert_eq!(answered.outcome, FormOutcome::Unknown);
    mock.clear_http_status().await;
    settle(&m, State::Ready).await;
    assert_eq!(calls(&mock).await.len(), 4);
}

#[tokio::test]
async fn only_so_many_forms_wait() {
    let (_mock, host, m) = ready().await;
    for _ in 0..MAX_OPEN {
        ask(&host, &m).await;
    }
    let refused = host.call(SEND, arguments()).await.unwrap_err();
    assert!(
        refused.starts_with("nothing was done: 20 forms"),
        "{refused}"
    );
    assert_eq!(m.forms().forms.len(), MAX_OPEN);
}

#[tokio::test]
async fn the_chat_that_called_hears_how_it_ended_and_nothing_the_server_said() {
    let (_mock, host, m) = ready().await;
    let ctx = iii_sdk::InvocationCtx {
        function_id: SEND.into(),
        invocation_id: "call".into(),
        caller: None,
        activation: None,
        observe_depth: 0,
        metadata: Some(json!({"__harness_session": "s_chat"})),
        traceparent: None,
        baggage: None,
    };
    let from_chat = || iii_sdk::scope(ctx.clone(), ask(&host, &m));
    let id = from_chat().await;
    m.answer_form(allow(&id)).await.unwrap();
    let id = from_chat().await;
    let declined = answer(&id, "decline", json!({}));
    m.answer_form(declined).await.unwrap();
    let told = host.told();
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told.iter().all(|(session, text)| session == "s_chat"
        && text.starts_with("[notification] mcp-client: the form of `mcp::srv::send_message` ")));
    assert!(told[0].1.contains("the call finished") && !told[0].1.contains("sent"));
    assert!(told[1].1.contains("was declined. Do not call it again"));
}
