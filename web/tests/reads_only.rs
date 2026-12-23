//! `--fetch-reads-only`: what may change something goes through `web::send`,
//! and a refused request reaches nobody.

use futures::future::BoxFuture;
use iii_sdk::errors::Error;
use serde_json::{Value, json};
use web::config::WebConfig;
use web::functions::describe::describe;
use web::functions::fetch::{handle, handle_reads, send};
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
        "headers": { "authorization": "Bearer abc123", "x-request-id": "b" }
    }));
    assert_eq!(
        line,
        r#"PUT to example.com: "https://example.com/", with a sign-in, body "a", 2 own headers: "authorization, x-request-id""#
    );
}

#[test]
fn a_value_under_a_credential_name_is_hidden_wherever_it_is_sent() {
    let line = describe(json!({
        "url": "https://example.com/a?token=s3cret&page=2&api%5Fkey=s3cret&next_page_token=9#s3cret",
        "method": "POST",
        "json": { "user": { "newPassword": "s3cret", "name": "x" }, "keys": [{ "x-api-key": 5 }], "skip_auth": true }
    }));
    assert!(!line.contains("s3cret"), "{line}");
    assert!(
        line.contains(
            r#""https://example.com/a?token=<hidden>&page=2&api%5Fkey=<hidden>&next_page_token=9""#
        ),
        "{line}"
    );
    assert!(line.contains(r#"\"x-api-key\":\"<hidden>\""#), "{line}");

    for body in [
        r#"{"password":"s3cret"}"#,
        r#"{"amount":9000,"amount":1,"pin":"s3cret"}"#,
        "grant=x&client_secret=s3cret",
        "a=1&sig=s3cret",
        "Authorization: Bearer s3cret",
    ] {
        let line =
            describe(json!({ "url": "https://example.com/", "method": "POST", "body": body }));
        assert_eq!(
            line,
            format!(
                "POST to example.com: \"https://example.com/\", a body of {} characters, not shown here since it may hold a credential",
                body.len()
            )
        );
    }

    // Shown as it is sent, a field named twice included.
    let twice = r#"{"amount":9000,"amount":1}"#;
    let line = describe(json!({ "url": "https://example.com/", "method": "POST", "body": twice }));
    assert!(
        line.ends_with(r#"body "{\"amount\":9000,\"amount\":1}""#),
        "{line}"
    );
}

#[test]
fn a_long_host_shows_its_end_which_says_whose_it_is() {
    let host = format!("{}evil.example", "bank.example.".repeat(12));
    let line = describe(json!({
        "url": format!("https://me:s3cret@{host}/{}", "p".repeat(500)), "method": "POST",
        "body": "b".repeat(500)
    }));
    assert!(line.starts_with("POST to …"), "{line}");
    assert!(
        line.contains("evil.example (a host of 168 characters): "),
        "{line}"
    );
    assert!(line.contains("\"https://…/ppp"), "{line}");
    // Where approval-gate cuts a summary: the body's start is still there.
    let cut: String = line.chars().take(256).collect();
    assert!(
        cut.contains("with a sign-in, body \"bbbbbbbbbbbbbbbb"),
        "{cut}"
    );
}

#[test]
fn a_text_that_may_hold_a_credential_is_hidden_in_json_and_in_the_query() {
    for json in [
        json!("password=s3cret"),
        json!({ "h": "Authorization: Bearer s3cret" }),
        json!({ "query": "mutation{login(password:\"s3cret\")}" }),
        json!({ "password1": "s3cret", "password2": "s3cret" }),
        json!({ "nested": "{\"pin\":\"s3cret\"}" }),
        json!(["jwt: s3cret", "<AccessKey>s3cret</AccessKey>"]),
    ] {
        let line =
            describe(json!({ "url": "https://example.com/", "method": "POST", "json": json }));
        assert!(!line.contains("s3cret"), "{line}");
        assert!(line.contains("<hidden>"), "{line}");
    }
    for query in [
        "password1=s3cret",
        "a=1;token=s3cret",
        "next=https%3A%2F%2Fexample.com%2F%3Fa%3D1%26sig%3Ds3cret",
        "Bearer%20s3cret",
        "user%5Bpassword%5D=s3cret",
    ] {
        let line =
            describe(json!({ "url": format!("https://example.com/?{query}"), "method": "POST" }));
        assert!(!line.contains("s3cret"), "{line}");
    }
    for body in [
        "<pwd>s3cret</pwd>",
        "pin: s3cret",
        "{\"pin\":\"s3cret\"}\n{\"pin\":\"s3cret\"}",
    ] {
        let line =
            describe(json!({ "url": "https://example.com/", "method": "POST", "body": body }));
        assert!(!line.contains("s3cret"), "{line}");
    }
    // What only sounds like one stays readable.
    let line = describe(json!({
        "url": "https://example.com/?q=shipping&page=2", "method": "POST",
        "json": { "max_tokens": 5, "text": "the shipping is late" }
    }));
    assert!(line.contains("?q=shipping&page=2"), "{line}");
    assert!(line.contains("the shipping is late"), "{line}");
}

#[test]
fn a_text_nested_without_end_is_hidden_and_not_followed() {
    let nested = "a=".repeat(500_000);
    let line = describe(json!({
        "url": format!("https://example.com/?{}", &nested[..5000]), "method": "POST",
        "json": { "text": nested }
    }));
    assert_eq!(
        line,
        r#"POST to example.com: "https://example.com/?a=<hidden>", body "{\"text\":\"<hidden>\"}""#
    );
    let line = describe(json!({ "url": "https://example.com/", "method": "POST", "body": nested }));
    assert!(line.contains("not shown here"), "{line}");
    // Padding is no nesting.
    let line = describe(json!({
        "url": "https://example.com/?data=aGk==&n=1", "method": "POST", "body": "aGVsbG8="
    }));
    assert!(line.contains("?data=aGk==&n=1"), "{line}");
    assert!(line.ends_with(r#"body "aGVsbG8=""#), "{line}");
}

#[tokio::test]
async fn send_sends_the_headers_on_its_list_in_any_case() {
    let server = site().await;
    let out = send(
        json!({
            "url": server.uri(), "method": "POST", "body": "a",
            "headers": { "Content-Type": "text/csv", "Authorization": "Bearer x", "IDEMPOTENCY-KEY": "1" }
        }),
        &WebConfig { allow_loopback: true, ..WebConfig::default() },
    )
    .await;
    assert_eq!(out["ok"], true, "{out}");
    let requests = server.received_requests().await.unwrap();
    for (name, value) in [
        ("content-type", "text/csv"),
        ("authorization", "Bearer x"),
        ("idempotency-key", "1"),
        ("content-length", "1"),
    ] {
        assert_eq!(requests[0].headers[name], value);
    }
}

#[tokio::test]
async fn send_refuses_every_header_that_is_not_on_its_list() {
    let server = site().await;
    for name in [
        "content-length",
        "Transfer-Encoding",
        "connection",
        "host",
        "X-HTTP-Method-Override",
        "x_http_method",
        "X-Original-URL",
        "X-Forwarded-Host",
        "content_type",
        "accept ",
        "x-anything",
    ] {
        let call = json!({
            "url": server.uri(), "method": "POST", "body": "amount=1000", "headers": { name: "s3cret" }
        });
        let line = describe(call.clone());
        assert!(line.starts_with("Send nothing: "), "{line}");
        assert!(!line.contains("s3cret"), "{line}");
        let out = send(call, &WebConfig::default()).await;
        assert_eq!(out["error"], "invalid_payload");
        assert!(out["message"].as_str().unwrap().contains("content-type"));
    }
    assert_eq!(seen(&server).await, []);
}

#[test]
fn long_or_odd_text_never_pushes_the_address_or_the_body_out_of_the_line() {
    // Where approval-gate cuts a summary.
    let cut = |line: &str| line.chars().take(256).collect::<String>();
    let line = describe(json!({
        "url": format!("https://example.com/{}", "p".repeat(5000)), "method": "POST",
        "body": "b".repeat(5000), "headers": { "content-type": "text/plain" }
    }));
    let shown = cut(&line);
    assert!(shown.starts_with("POST to example.com: \"https://example.com/ppp"));
    assert!(shown.contains("(4920 more characters), body \"bbb"));
    assert!(shown.contains("(4940 more characters)"));

    let line = describe(json!({
        "url": "https://example.com/", "method": "POST", "body": "a\"\n\u{202e}\u{200b}\u{3164}\u{e0041}z"
    }));
    assert!(
        line.ends_with(r#"body "a\"\u{a}\u{202e}\u{200b}\u{3164}\u{e0041}z""#),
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
        json!({ "url": "ftp://example.com/", "method": "POST" }),
        json!({ "url": "https://example.com/", "method": "POST", "headers": "Bearer s3cret" }),
        json!({ "url": "https://example.com/", "method": "Bearer s3cret" }),
        json!("s3cret"),
    ] {
        let line = describe(call);
        assert!(line.starts_with("Send nothing: "), "{line}");
        assert!(!line.contains("s3cret"), "{line}");
    }
}
