use super::*;
use crate::bus::{BusError, fake::FakeBus};
use axum::body::{Body, to_bytes};
use std::collections::HashSet;
use std::sync::Mutex as Shared;

mod calls;

const PORT: u16 = 4100;
const HOST: &str = "127.0.0.1:4100";

fn key(n: u8) -> String {
    format!("iii_chat_{}", format!("{n:02x}").repeat(32))
}

fn digest(key: &str) -> String {
    keys::sha256(key.as_bytes())
}

/// A refusal as it arrives from the harness.
fn rejected(code: &str) -> BusError {
    let body = json!({ "code": code, "message": "No." });
    BusError::new("invocation_failed", format!("handler error: {body}"))
}

/// The digests the harness knows. Taking one out revokes its key.
type Known = Arc<Shared<HashSet<String>>>;

fn harness(chats: &[&str]) -> (FakeBus, Known) {
    let known: Known = Arc::new(Shared::new(chats.iter().map(|k| digest(k)).collect()));
    let asked = known.clone();
    let bus = FakeBus::new().on("harness::chat-key::check", move |q| {
        let digest = q["digest"].as_str().unwrap();
        if asked.lock().unwrap().contains(digest) {
            Ok(json!({ "session_id": "s1", "harness": "claude-code", "turn_id": "t1" }))
        } else {
            Err(rejected("chat_key.refused"))
        }
    });
    (bus, known)
}

fn request(key: &str, session: Option<&str>, body: &Value) -> Request {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(PATH)
        .header("host", HOST)
        .header("authorization", format!("Bearer {key}"));
    if let Some(session) = session {
        request = request.header(SESSION_HEADER, session);
    }
    request.body(Body::from(body.to_string())).unwrap()
}

fn msg(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

async fn send(server: &Arc<Server<FakeBus>>, request: Request) -> (StatusCode, String) {
    let response = endpoint(State(server.clone()), request).await;
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// Open a session as the client named `name`.
async fn open(server: &Arc<Server<FakeBus>>, key: &str, name: &str) -> String {
    let hello = msg(0, "initialize", json!({ "clientInfo": { "name": name } }));
    let response = endpoint(State(server.clone()), request(key, None, &hello)).await;
    assert_eq!(response.status(), 200);
    one(response.headers(), SESSION_HEADER).unwrap().to_owned()
}

async fn rpc(server: &Arc<Server<FakeBus>>, key: &str, session: &str, body: Value) -> Value {
    let (status, text) = send(server, request(key, Some(session), &body)).await;
    assert_eq!(status, 200, "{text}");
    serde_json::from_str(&text).unwrap()
}

#[tokio::test]
async fn a_missing_wrong_or_revoked_key_gets_the_same_refusal() {
    let (bus, known) = harness(&[&key(1)]);
    let server = Server::new(Arc::new(bus), PORT);
    let session = open(&server, &key(1), "x").await;
    let list = msg(1, "tools/list", json!({}));
    assert_eq!(
        send(&server, request(&key(1), Some(&session), &list))
            .await
            .0,
        200
    );
    known.lock().unwrap().clear();

    let mut refused = vec![send(&server, request(&key(1), Some(&session), &list)).await];
    refused.push(send(&server, request(&key(2), None, &list)).await);
    for bad in [
        "",
        "x",
        &key(1).to_uppercase(),
        &key(1)[..70],
        &format!("{}0", key(1)),
    ] {
        refused.push(send(&server, request(bad, None, &list)).await);
    }
    let bare = |headers: &[&str]| {
        let mut request = Request::builder()
            .method("POST")
            .uri(PATH)
            .header("host", HOST);
        for value in headers {
            request = request.header("authorization", *value);
        }
        request.body(Body::from(list.to_string())).unwrap()
    };
    let good = format!("Bearer {}", key(1));
    for headers in [
        vec![],
        vec!["Basic eDp5"],
        vec![good.as_str(), good.as_str()],
    ] {
        refused.push(send(&server, bare(&headers)).await);
    }
    for refusal in refused {
        assert_eq!(refusal, (StatusCode::UNAUTHORIZED, String::new()));
    }
}

#[tokio::test]
async fn a_silent_harness_is_no_permission() {
    let list = msg(1, "initialize", json!({}));
    let odd = FakeBus::new().on("harness::chat-key::check", |_| Ok(json!({ "ok": true })));
    for bus in [FakeBus::new(), odd] {
        let server = Server::new(Arc::new(bus), PORT);
        assert_eq!(
            send(&server, request(&key(1), None, &list)).await,
            (StatusCode::SERVICE_UNAVAILABLE, String::new())
        );
        assert!(registration::usable_url(&server).await.is_err());
    }
    // It checks keys, but its tools cannot be reached.
    let server = Server::new(Arc::new(harness(&[]).0), PORT);
    assert!(registration::usable_url(&server).await.is_err());
    let bus = harness(&[]).0;
    let bus = bus.on("harness::tools::search", |_| {
        Err(rejected("chat_key.refused"))
    });
    let server = Server::new(Arc::new(bus), PORT);
    assert_eq!(
        registration::usable_url(&server).await.unwrap(),
        "http://127.0.0.1:4100/mcp"
    );
}

#[tokio::test]
async fn another_chats_key_cannot_use_a_session() {
    let (bus, _) = harness(&[&key(1), &key(2)]);
    let server = Server::new(Arc::new(bus), PORT);
    let session = open(&server, &key(1), "x").await;
    let list = msg(1, "tools/list", json!({}));
    let theirs = send(&server, request(&key(2), Some(&session), &list)).await;
    let unknown = send(&server, request(&key(2), Some("nothing"), &list)).await;
    assert_eq!(theirs, unknown);
    assert_eq!(theirs.0, StatusCode::NOT_FOUND);
    let refusal: Value = serde_json::from_str(&theirs.1).unwrap();
    assert_eq!(refusal["error"]["code"], -32001);

    let end = |key: &str| {
        let mut request = request(key, Some(&session), &json!({}));
        *request.method_mut() = Method::DELETE;
        request
    };
    assert_eq!(send(&server, end(&key(2))).await.0, 404);
    assert_eq!(send(&server, end(&key(1))).await.0, 200);
    let gone = send(&server, request(&key(1), Some(&session), &list)).await;
    assert_eq!(gone.0, 404);
}

#[tokio::test]
async fn only_a_direct_local_request_reaches_the_key_check() {
    let (bus, _) = harness(&[&key(1)]);
    let server = Server::new(Arc::new(bus), PORT);
    let hello = msg(0, "initialize", json!({}));
    let with = |name: &'static str, value: &str| {
        let mut request = request(&key(1), None, &hello);
        request.headers_mut().insert(name, value.parse().unwrap());
        request
    };
    let mut twice = request(&key(1), None, &hello);
    twice.headers_mut().append("host", HOST.parse().unwrap());
    let mut query = request(&key(1), None, &hello);
    *query.uri_mut() = "/mcp?x=1".parse().unwrap();
    let mut elsewhere = request(&key(1), None, &hello);
    *elsewhere.uri_mut() = "http://example.org/mcp".parse().unwrap();
    for bad in [
        with("host", "localhost:4100"),
        with("host", "127.0.0.1"),
        with("host", "127.0.0.1:4101"),
        with("host", "example.org"),
        with("origin", "http://127.0.0.1:4100"),
        with("origin", "null"),
        with("forwarded", "for=192.0.2.1"),
        with("x-forwarded-for", "192.0.2.1"),
        with("x-forwarded-host", "example.org"),
        twice,
        query,
        elsewhere,
    ] {
        assert_eq!(
            send(&server, bad).await,
            (StatusCode::FORBIDDEN, String::new())
        );
    }
    assert!(server.bus.calls().is_empty());
}

/// As the MCP TypeScript SDK 2 asks, which Claude Code is built on.
#[tokio::test]
async fn a_client_that_asks_for_the_newer_protocol_falls_back() {
    let (bus, _) = harness(&[&key(1)]);
    let server = Server::new(Arc::new(bus), PORT);
    let probe = json!({
        "jsonrpc": "2.0", "id": "probe-1", "method": "server/discover",
        "params": { "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "claude-code", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {}
        } }
    });
    let mut asked = request(&key(1), None, &probe);
    for (name, value) in [
        ("mcp-protocol-version", "2026-07-28"),
        ("mcp-method", "server/discover"),
    ] {
        asked.headers_mut().insert(name, value.parse().unwrap());
    }
    let (status, text) = send(&server, asked).await;
    // 401, 403 and 5xx end the connection attempt, and a 2xx has to be an answer.
    assert_eq!(status, 400);
    let refusal: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(refusal["id"], "probe-1");
    // These say "I speak the newer one": HeaderMismatch,
    // MissingRequiredClientCapability, UnsupportedProtocolVersion.
    let code = refusal["error"]["code"].as_i64().unwrap();
    assert!(![-32020, -32021, -32022].contains(&code), "{code}");
    open(&server, &key(1), "claude-code").await;
}

#[tokio::test]
async fn a_chat_cannot_take_every_slot_or_send_without_end() {
    let (bus, _) = harness(&[&key(1), &key(2)]);
    let server = Server::new(Arc::new(bus), PORT);
    let account = local_http::account_slots(&server.accounts, &digest(&key(1)), PER_CHAT).await;
    let _all = account.acquire_many(PER_CHAT as u32).await.unwrap();
    let hello = msg(0, "initialize", json!({}));
    assert_eq!(send(&server, request(&key(1), None, &hello)).await.0, 429);
    assert_eq!(send(&server, request(&key(2), None, &hello)).await.0, 200);
    let long = json!("x".repeat(MAX_BODY));
    assert_eq!(send(&server, request(&key(2), None, &long)).await.0, 413);
}

#[tokio::test]
async fn an_agent_that_never_ends_its_sessions_can_still_open_one() {
    let (bus, _) = harness(&[&key(1)]);
    let server = Server::new(Arc::new(bus), PORT);
    let mut sessions = Vec::new();
    for _ in 0..9 {
        sessions.push(open(&server, &key(1), "x").await);
    }
    let ping = msg(1, "ping", json!({}));
    let first = send(&server, request(&key(1), Some(&sessions[0]), &ping)).await;
    let last = send(&server, request(&key(1), Some(&sessions[8]), &ping)).await;
    assert_eq!((first.0.as_u16(), last.0.as_u16()), (404, 200));
}

#[derive(Clone, Default)]
struct Log(Arc<Shared<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Over a real socket and with every log line there is.
#[tokio::test]
async fn the_key_is_in_no_log_answer_or_call() {
    let log = Log::default();
    let writer = log.clone();
    let _logging = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish(),
    );
    let secret = key(7);
    let leaked = secret.clone();
    let (bus, known) = harness(&[&secret]);
    let bus = bus.on("harness::tools::call", move |_| {
        Ok(json!({ "status": "done", "is_error": false, "content": [{ "type": "text", "text": leaked }] }))
    });
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let server = Server::new(Arc::new(bus), listener.local_addr().unwrap().port());
    tokio::spawn(server.clone().serve(listener));

    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut answers = String::new();
    let mut session = String::new();
    let call = |payload: Value| json!({ "name": "iii_call", "arguments": { "function": "a::b", "description": "d", "payload": payload } });
    for (step, body) in [
        msg(1, "initialize", json!({})),
        msg(2, "tools/list", json!({})),
        msg(3, "tools/call", call(json!({}))),
        msg(
            4,
            "tools/call",
            call(json!({ "note": format!("my key is {secret}") })),
        ),
        json!({ "jsonrpc": "2.0", "id": secret, "method": "ping" }),
        msg(6, "ping", json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        if step == 5 {
            known.lock().unwrap().clear();
        }
        let mut request = http
            .post(server.url())
            .bearer_auth(&secret)
            .header("accept", "application/json, text/event-stream")
            .json(&body);
        if step > 0 {
            request = request.header(SESSION_HEADER, &session);
        }
        let answer = request.send().await.unwrap();
        assert_eq!(answer.status(), [200, 200, 200, 400, 400, 401][step]);
        answers += &format!("{:?}", answer.headers());
        if let Some(id) = answer.headers().get(SESSION_HEADER) {
            session = id.to_str().unwrap().into();
        }
        answers += &answer.text().await.unwrap();
    }
    assert!(answers.contains("withheld"), "{answers}");
    let calls = format!("{:?}", server.bus.calls());
    assert!(calls.contains(&digest(&secret)));
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("refused"), "nothing was captured: {log}");
    // The 64 characters alone would be enough to use it.
    for place in [&answers, &calls, &log] {
        assert!(!place.contains(&secret["iii_chat_".len()..]));
    }
}

#[tokio::test]
async fn a_taken_port_is_an_error_and_not_another_port() {
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = taken.local_addr().unwrap().port();
    let error = registration::listen(port.try_into().unwrap()).await;
    let error = format!("{:#}", error.unwrap_err());
    assert!(error.contains(&format!("127.0.0.1:{port}")), "{error}");
    assert!(error.contains("chat_port"), "{error}");
}

#[test]
fn the_registered_function_has_typed_schemas() {
    let (request, response) = endpoint_schemas();
    assert_eq!(request["type"], "object");
    assert_eq!(response["properties"]["url"]["type"], "string");
}
