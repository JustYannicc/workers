//! `servers::check`: one harmless request that says whether a server still
//! takes the sign-in it has, and leaves a working server alone.
mod support;

use mcp_client::server::{
    Manager, State,
    check::{CheckOutcome, Checked},
};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use support::{
    ECHO, FakeHost, WAIT,
    as_mock::{AsMock, VAULT_REF, age_stored_token, challenged, oauth, refreshes, sign_in, stored},
    connect,
    mcp_mock::{McpMock, echo_mock},
    server,
};

async fn outcome(m: &Arc<Manager>) -> CheckOutcome {
    m.check("srv").await.unwrap().outcome
}

async fn state(m: &Arc<Manager>) -> String {
    server(m, "srv").await["state"].as_str().unwrap().into()
}

async fn signed_in() -> (McpMock, AsMock, Arc<FakeHost>, Arc<Manager>) {
    let (mock, as_mock, host, m) = challenged().await;
    sign_in(&m, &as_mock).await;
    (mock, as_mock, host, m)
}

/// Signed in at an entry that says it takes a sign-in, as every managed one
/// does: it connects with the stored session or not at all.
async fn declared() -> (McpMock, AsMock, Arc<FakeHost>, Arc<Manager>) {
    let mock = echo_mock().await;
    let as_mock = AsMock::start(&mock).await;
    let host = FakeHost::new();
    let m = connect(&host, oauth(&mock, json!({"type": "oauth"}))).await;
    assert!(m.wait_for("srv", State::NeedsLogin, WAIT).await);
    sign_in(&m, &as_mock).await;
    (mock, as_mock, host, m)
}

const BARE: &[(&str, &str)] = &[];

#[tokio::test]
async fn a_check_lists_the_tools_once_and_calls_none() {
    let (mock, _as_mock, _host, m) = signed_in().await;
    let before = mock.requests("tools/list").await.len();
    let shakes = mock.requests("initialize").await.len();
    let Checked {
        outcome,
        at,
        retry_after_secs,
    } = m.check("srv").await.unwrap();
    assert_eq!(outcome, CheckOutcome::Answered);
    assert!(at > 0 && retry_after_secs.is_none());
    assert_eq!(mock.requests("tools/list").await.len(), before + 1);
    assert_eq!(mock.requests("initialize").await.len(), shakes);
    assert!(mock.requests("tools/call").await.is_empty());
    assert!(m.check("nope").await.is_err());
}

#[tokio::test]
async fn trouble_at_the_server_leaves_a_working_account_as_it_is() {
    let (mock, _as_mock, _host, m) = signed_in().await;
    let shakes = mock.requests("initialize").await.len();
    let scope = [(
        "www-authenticate",
        r#"Bearer error="insufficient_scope", scope="read""#,
    )];
    let later = [("retry-after", "90")];
    for (status, headers, expected, wait) in [
        (500, BARE, CheckOutcome::Unanswered, None),
        (503, BARE, CheckOutcome::Unanswered, None),
        (429, &later[..], CheckOutcome::Unanswered, Some(90)),
        (418, BARE, CheckOutcome::Unanswered, None),
        (402, BARE, CheckOutcome::Unpaid, None),
        (403, BARE, CheckOutcome::Forbidden, None),
        (403, &scope[..], CheckOutcome::AccountRefused, None),
    ] {
        mock.http_status("tools/list", status, headers).await;
        let checked = m.check("srv").await.unwrap();
        assert_eq!(
            (checked.outcome, checked.retry_after_secs),
            (expected, wait),
            "{status}"
        );
        assert_eq!(state(&m).await, "ready", "{status}");
    }
    mock.clear_http_status().await;
    mock.delay("tools/list", Duration::from_secs(5)).await;
    assert_eq!(outcome(&m).await, CheckOutcome::Unanswered);
    assert_eq!(state(&m).await, "ready");
    mock.delay("tools/list", Duration::ZERO).await;
    assert_eq!(outcome(&m).await, CheckOutcome::Answered);
    assert_eq!(
        mock.requests("initialize").await.len(),
        shakes,
        "never reconnected"
    );
}

#[tokio::test]
async fn a_401_counts_only_once_the_renewed_token_is_refused_too() {
    // With a challenge rmcp renews it. Without one, as some servers answer, this client does.
    let challenge = [("www-authenticate", r#"Bearer error="invalid_token""#)];
    for headers in [&challenge[..], BARE] {
        let (mock, as_mock, _host, m) = signed_in().await;
        as_mock.expire_access_token().await;
        assert_eq!(
            outcome(&m).await,
            CheckOutcome::Answered,
            "a new token was taken"
        );
        assert_eq!(state(&m).await, "ready");
        let renewed = refreshes(&as_mock.token_requests().await);
        mock.http_status("tools/list", 401, headers).await;
        assert_eq!(outcome(&m).await, CheckOutcome::SignInRefused);
        assert_eq!(state(&m).await, "needs_login");
        assert_eq!(refreshes(&as_mock.token_requests().await), renewed + 1);
        assert_eq!(
            outcome(&m).await,
            CheckOutcome::SignInRefused,
            "and stays so"
        );
    }
}

#[tokio::test]
async fn a_bare_401_is_renewed_at_a_check_a_call_and_a_connect() {
    let (_mock, as_mock, host, m) = declared().await;
    as_mock.refuse_barely().await;
    as_mock.expire_access_token().await;
    assert_eq!(outcome(&m).await, CheckOutcome::Answered);
    as_mock.expire_access_token().await;
    assert!(host.call(ECHO, json!({})).await.is_ok());
    as_mock.expire_access_token().await;
    m.reconnect("srv").await.unwrap();
    assert!(m.wait_for("srv", State::Ready, WAIT).await);
    assert_eq!(refreshes(&as_mock.token_requests().await), 3);
    // Once no renewal is to be had, the same connect asks for a sign-in.
    as_mock.reject_refresh().await;
    as_mock.expire_access_token().await;
    m.reconnect("srv").await.unwrap();
    assert!(m.wait_for("srv", State::NeedsLogin, WAIT).await);
}

#[tokio::test]
async fn a_provider_that_forgot_the_client_needs_a_new_sign_in() {
    // rmcp renews after a 401 with a challenge, this client after one without.
    for barely in [false, true] {
        let (_mock, as_mock, _host, m) = declared().await;
        if barely {
            as_mock.refuse_barely().await;
        }
        as_mock.forget_client().await;
        as_mock.expire_access_token().await;
        assert_eq!(outcome(&m).await, CheckOutcome::SignInRefused, "{barely}");
        assert_eq!(state(&m).await, "needs_login", "{barely}");
    }
    // The same while connecting.
    let (_mock, as_mock, _host, m) = declared().await;
    as_mock.forget_client().await;
    as_mock.expire_access_token().await;
    m.reconnect("srv").await.unwrap();
    assert!(m.wait_for("srv", State::NeedsLogin, WAIT).await);
}

#[tokio::test]
async fn the_first_list_of_a_connection_renews_and_refuses_as_a_call_does() {
    let (mock, as_mock, _host, m) = declared().await;
    // The server greets anyone and refuses the list.
    mock.http_status("tools/list", 401, BARE).await;
    let before = refreshes(&as_mock.token_requests().await);
    m.reconnect("srv").await.unwrap();
    assert!(m.wait_for("srv", State::NeedsLogin, WAIT).await);
    // Believed only of a second connection, each with a renewal of its own.
    assert_eq!(refreshes(&as_mock.token_requests().await), before + 2);
}

#[tokio::test]
async fn one_refused_first_list_does_not_sign_an_account_out() {
    let (mock, _as_mock, _host, m) = declared().await;
    let challenge = [("www-authenticate", r#"Bearer error="invalid_token""#)];
    mock.http_status("tools/list", 401, &challenge).await;
    m.reconnect("srv").await.unwrap();
    assert!(m.wait_for("srv", State::Unavailable, WAIT).await);
    mock.clear_http_status().await;
    assert!(m.wait_for("srv", State::Ready, WAIT).await);
}

#[tokio::test]
async fn a_list_asked_for_again_renews_once_before_it_believes_a_bare_401() {
    let (mock, as_mock, host, m) = declared().await;
    mock.http_status("tools/list", 401, BARE).await;
    // A -32602 asks for the re-list.
    mock.on_call_error("echo", -32602, "bad").await;
    assert!(host.call(ECHO, json!({})).await.is_err());
    assert!(m.wait_for("srv", State::NeedsLogin, WAIT).await);
    assert_eq!(refreshes(&as_mock.token_requests().await), 1);
}

#[tokio::test]
async fn requests_refused_together_renew_once() {
    let (_mock, as_mock, host, m) = declared().await;
    as_mock.refuse_barely().await;
    as_mock.expire_access_token().await;
    as_mock.hold_refresh(Duration::from_millis(200)).await;
    let call = || host.call(ECHO, json!({}));
    let (a, b, c) = tokio::join!(call(), call(), outcome(&m));
    assert!(a.is_ok() && b.is_ok(), "{a:?} {b:?}");
    assert_eq!(c, CheckOutcome::Answered);
    assert_eq!(refreshes(&as_mock.token_requests().await), 1);
}

#[tokio::test]
async fn a_credential_acquired_again_answers_the_check_that_asked_for_it() {
    let mock = echo_mock().await;
    let host = FakeHost::new();
    host.set_secret("secret://APP_SECRET", "shh");
    let token_url = mock.token_endpoint("tok-1").await;
    mock.require_bearer("tok-1").await;
    let auth = json!({"type": "client_credentials", "token_url": token_url,
        "client_id": "app-1", "client_secret": "secret://APP_SECRET"});
    let m = connect(&host, oauth(&mock, auth)).await;
    assert!(m.wait_for("srv", State::Ready, WAIT).await);
    // The token ran out: the server takes only a new one.
    mock.token_endpoint("tok-2").await;
    mock.require_bearer("tok-2").await;
    assert_eq!(outcome(&m).await, CheckOutcome::Answered);
    assert_eq!(state(&m).await, "ready");
    // And when none it can get is taken any more, that is an answer too.
    mock.require_bearer("never-issued").await;
    assert_eq!(outcome(&m).await, CheckOutcome::SignInRefused);
    assert_eq!(state(&m).await, "auth_failed");
}

#[tokio::test]
async fn a_server_that_lists_its_tools_to_anyone_proves_nothing_without_a_token() {
    let (mock, as_mock, host, m) = signed_in().await;
    // The stored token is at its end and cannot be renewed.
    as_mock.reject_refresh().await;
    age_stored_token(&host);
    let before = mock.requests("tools/list").await.len();
    assert_eq!(outcome(&m).await, CheckOutcome::SignInRefused);
    assert_eq!(
        mock.requests("tools/list").await.len(),
        before,
        "nothing was sent"
    );
}

#[tokio::test]
async fn a_session_whose_token_ended_for_good_never_becomes_ready_as_nobody() {
    let (mock, _as_mock, host, m) = declared().await;
    // At its end, and the provider gave no refresh token.
    let mut session = stored(&host);
    session["credentials"]["token_received_at"] = json!(1);
    let token = session["credentials"]["token_response"].as_object_mut();
    token.unwrap().remove("refresh_token").unwrap();
    host.set_secret(VAULT_REF, &session.to_string());
    let shakes = mock.requests("initialize").await.len();
    m.reconnect("srv").await.unwrap();
    assert!(m.wait_for("srv", State::NeedsLogin, WAIT).await);
    assert_eq!(mock.requests("initialize").await.len(), shakes);
}

#[tokio::test]
async fn a_vault_that_does_not_answer_says_nothing_of_the_account() {
    let (_mock, _as_mock, host, m) = signed_in().await;
    host.set_unreachable(true);
    assert_eq!(outcome(&m).await, CheckOutcome::Unanswered);
    assert_eq!(state(&m).await, "ready");
    host.set_unreachable(false);
    assert_eq!(outcome(&m).await, CheckOutcome::Answered);
}

#[tokio::test]
async fn a_server_that_is_not_up_is_told_apart_from_one_that_needs_a_sign_in() {
    let (_mock, _as_mock, _host, m) = challenged().await;
    assert_eq!(outcome(&m).await, CheckOutcome::SignInRefused);

    // Nothing listens there.
    let srv = json!({"type": "http", "url": "http://127.0.0.1:1/mcp"});
    let config = json!({"mcpServers": {"srv": srv}});
    let m = connect(&FakeHost::new(), config).await;
    assert!(m.wait_for("srv", State::Unavailable, WAIT).await);
    assert_eq!(outcome(&m).await, CheckOutcome::Unanswered);
}
