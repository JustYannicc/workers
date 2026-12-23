//! `--fetch-reads-only`: what may change something goes through `web::send`,
//! and a refused request reaches nobody.

use futures::future::BoxFuture;
use iii_sdk::errors::Error;
use serde_json::{Value, json};
use web::config::WebConfig;
use web::functions::fetch::{describe, handle, handle_reads, send};
use web::page_reader::{FunctionCaller, Origin};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// No page reader is configured, so nothing may be called.
struct Never;
impl FunctionCaller for Never {
    fn call<'a>(&'a self, _: &'a str, _: Value, _: u64) -> BoxFuture<'a, Result<Value, Error>> {
        panic!("no page reader is configured")
    }
}

async fn site() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_body_string("here"))
        .mount(&server)
        .await;
    server
}

async fn fetch(payload: Value) -> Value {
    handle_reads(payload, &WebConfig::default(), &Never, &Origin::default()).await
}

/// The method and body of each request the site got.
async fn seen(server: &MockServer) -> Vec<(String, String)> {
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .map(|r| {
            (
                r.method.to_string(),
                String::from_utf8_lossy(&r.body).into_owned(),
            )
        })
        .collect()
}

#[tokio::test]
async fn fetch_refuses_what_may_change_something_and_sends_nothing() {
    let server = site().await;
    let url = server.uri();
    for payload in [
        json!({ "url": url, "method": "POST", "json": { "a": 1 } }),
        json!({ "url": url, "method": "put", "body": "a" }),
        json!({ "url": url, "method": "PATCH" }),
        json!({ "url": url, "method": "delete" }),
        json!({ "url": url, "method": "OPTIONS" }),
        json!({ "url": url, "headers": { "X-HTTP-Method-Override": "DELETE" } }),
        json!({ "url": url, "method": "HEAD", "headers": { "x-method-override": "POST" } }),
        json!({ "url": url, "headers": { "X_HTTP_Method_Override": "POST" } }),
    ] {
        let out = fetch(payload.clone()).await;
        assert_eq!(out["ok"], false, "{payload}");
        assert_eq!(out["error"], "read_only", "{payload}");
        assert!(out["message"].as_str().unwrap().contains("web::send"));
    }
    assert_eq!(seen(&server).await, []);
}

#[tokio::test]
async fn fetch_still_reads_and_a_body_on_a_read_never_leaves() {
    let server = site().await;
    let url = server.uri();
    for payload in [
        json!({ "url": url }),
        json!({ "url": url, "method": "head" }),
        json!({ "url": url, "method": "GET", "body": "secret", "json": { "a": "secret" } }),
    ] {
        let out = fetch(payload).await;
        assert_eq!(out["ok"], true);
    }
    let none = String::new();
    assert_eq!(
        seen(&server).await,
        [
            ("GET".to_string(), none.clone()),
            ("HEAD".to_string(), none.clone()),
            ("GET".to_string(), none),
        ]
    );
}

#[tokio::test]
async fn a_request_that_is_wrong_is_answered_as_without_the_flag() {
    for payload in [
        json!({}),
        json!({ "url": "https://x.test/", "method": "SEND" }),
        json!({ "url": "https://x.test/", "method": "POST ", "body": "a" }),
        json!({ "url": "ftp://x.test/" }),
    ] {
        let without = handle(
            payload.clone(),
            &WebConfig::default(),
            &Never,
            &Origin::default(),
        )
        .await;
        assert_eq!(fetch(payload).await, without);
    }
}

#[tokio::test]
async fn without_the_flag_fetch_takes_every_method() {
    let server = site().await;
    let out = handle(
        json!({ "url": server.uri(), "method": "POST", "body": "a" }),
        &WebConfig::default(),
        &Never,
        &Origin::default(),
    )
    .await;
    assert_eq!(out["ok"], true);
    assert_eq!(seen(&server).await, [("POST".to_string(), "a".to_string())]);
}

#[tokio::test]
async fn send_sends_and_never_reads() {
    let server = site().await;
    let url = server.uri();
    let cfg = WebConfig::default();
    let out = send(json!({ "url": url, "method": "post", "body": "a" }), &cfg).await;
    assert_eq!(out["ok"], true);
    assert_eq!(out["body"], "here");
    for read in [
        json!({ "url": url }),
        json!({ "url": url, "method": "GET" }),
        json!({ "url": url, "method": "head" }),
    ] {
        let out = send(read, &cfg).await;
        assert_eq!(out["error"], "invalid_payload");
        assert!(out["message"].as_str().unwrap().contains("web::fetch"));
    }
    assert_eq!(seen(&server).await, [("POST".to_string(), "a".to_string())]);
}

#[tokio::test]
async fn send_goes_to_the_address_given_and_no_other() {
    let stranger = site().await;
    let cfg = WebConfig::default();
    for status in [301, 302, 303, 307, 308] {
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(
                ResponseTemplate::new(status).insert_header("location", stranger.uri().as_str()),
            )
            .mount(&server)
            .await;
        let payload = json!({ "url": server.uri(), "method": "POST", "body": "secret" });
        let out = send(payload.clone(), &cfg).await;
        assert_eq!(out["status"], status);
        assert_eq!(out["headers"]["location"], stranger.uri());
        assert_eq!(seen(&server).await.len(), 1);

        let mut follow = payload;
        follow["follow_redirects"] = json!(true);
        let out = send(follow, &cfg).await;
        assert_eq!(out["error"], "invalid_payload");
        assert_eq!(seen(&server).await.len(), 1);
    }
    assert_eq!(seen(&stranger).await, []);
}

#[tokio::test]
async fn send_keeps_the_address_guard() {
    let cfg = WebConfig {
        allow_loopback: false,
        ..WebConfig::default()
    };
    let server = site().await;
    for url in [server.uri(), "http://169.254.169.254/".to_string()] {
        let out = send(json!({ "url": url, "method": "POST" }), &cfg).await;
        assert_eq!(out["error"], "blocked_host");
    }
    assert_eq!(seen(&server).await, []);
}

#[tokio::test]
async fn send_reads_no_window_since_each_would_send_again() {
    let server = site().await;
    let out = send(
        json!({ "url": server.uri(), "method": "POST", "format": "text", "offset": 0 }),
        &WebConfig::default(),
    )
    .await;
    assert_eq!(out["error"], "invalid_payload");
    assert_eq!(seen(&server).await, []);
}

#[test]
fn the_person_deciding_reads_the_method_the_address_and_the_body() {
    assert_eq!(
        describe(json!({
            "url": "https://api.example.com/things?a=1", "method": "post", "json": { "name": "x" }
        })),
        r#"POST to api.example.com: "https://api.example.com/things?a=1", body "{\"name\":\"x\"}""#
    );
    assert_eq!(
        describe(json!({ "url": "https://example.com/7", "method": "DELETE" })),
        r#"DELETE to example.com: "https://example.com/7", without a body"#
    );
}

#[test]
fn the_line_keeps_secrets_out_and_says_that_they_are_there() {
    let line = describe(json!({
        "url": "https://me:hunter2@example.com/", "method": "PUT", "body": "a",
        "headers": { "authorization": "Bearer abc123", "x-kind": "b" }
    }));
    assert_eq!(
        line,
        r#"PUT to example.com: "https://example.com/", with a sign-in in the address, body "a", 2 own headers: "authorization, x-kind""#
    );
}

#[test]
fn long_or_odd_text_never_pushes_the_address_or_the_body_out_of_the_line() {
    // Where approval-gate cuts a summary.
    let cut = |line: &str| line.chars().take(256).collect::<String>();
    let line = describe(json!({
        "url": format!("https://example.com/{}", "p".repeat(5000)), "method": "POST",
        "body": "b".repeat(5000), "headers": { "h".repeat(5000): "v" }
    }));
    let shown = cut(&line);
    assert!(shown.starts_with("POST to example.com: \"https://example.com/ppp"));
    assert!(shown.contains("(4920 more characters), body \"bbb"));
    assert!(shown.contains("(4940 more characters)"));

    let line = describe(json!({
        "url": "https://example.com/", "method": "POST", "body": "a\"\n\u{202e}\u{200b}z"
    }));
    assert!(
        line.ends_with(r#"body "a\"\u{a}\u{202e}\u{200b}z""#),
        "{line}"
    );
}

#[test]
fn a_call_that_sends_nothing_is_described_as_that() {
    for call in [
        json!({ "url": "https://example.com/" }),
        json!({ "url": "https://example.com/", "method": "POST", "follow_redirects": true }),
        json!({ "url": "not an address", "method": "POST" }),
        json!({ "method": "POST" }),
    ] {
        assert!(describe(call).starts_with("Send nothing: "));
    }
}
