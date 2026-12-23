use super::*;

const ADD: &str = "books::add";

/// A policy that also offers a change, and a function without any mark.
fn offering() -> Policy {
    let mut p = policy();
    for id in [ADD, "forge::issues"] {
        let owner = id.split("::").next().unwrap();
        p.calls.insert(id.into(), owner.into());
    }
    p.call_timeout_secs = 120;
    p
}

fn change(metadata: Value) -> Value {
    json!({"function_id":ADD,"namespace":"default","worker_name":"books","description":"Add a book","metadata":metadata,"request_schema":{"properties":{"title":{"type":"string"}}}})
}

fn with(metadata: Value) -> FakeBus {
    base()
        .on("engine::functions::info", move |_| {
            Ok(change(metadata.clone()))
        })
        .on(ADD, |_| Ok(json!({"id":"1"})))
}

fn add(input: Value) -> Value {
    json!({"name":"call","arguments":{"function_id":ADD,"input":input}})
}

fn ran(bus: &FakeBus) -> bool {
    bus.calls().iter().any(|(id, _)| id == ADD)
}

#[tokio::test]
async fn the_operator_can_offer_what_is_not_marked_as_a_read() {
    for metadata in [
        Value::Null,
        json!({}),
        json!({"read_only":false}),
        json!({"on_behalf":"nobody_else"}),
    ] {
        let bus = with(metadata.clone());
        let input = json!({"title":"Bearer of news","password":"in the plot"});
        let answer = legacy_run(&bus, &offering(), "s", &add(input.clone()))
            .await
            .unwrap();
        assert_eq!(answer, json!({"id":"1"}));
        assert_eq!(bus.calls().last().unwrap(), &(ADD.to_owned(), input));
        // Without the operator's word the same function stays closed.
        let bus = with(metadata);
        assert!(
            legacy_run(&bus, &policy(), "s", &add(json!({})))
                .await
                .is_err()
        );
        assert!(!ran(&bus));
    }
}

#[tokio::test]
async fn the_operators_word_covers_neither_credentials_nor_plumbing_nor_policy() {
    for metadata in [
        json!({"returns_credential":"the owner"}),
        json!({"internal":true}),
        json!({"ui":{"visibility":["app"]}}),
    ] {
        let bus = with(metadata);
        assert!(
            legacy_run(&bus, &offering(), "s", &add(json!({})))
                .await
                .is_err()
        );
        assert!(!ran(&bus));
    }
    let own = || with(json!({}));
    for bus in [
        own().on("policy::guard", |q| {
            let change = q["call"]["function_id"] == ADD;
            Ok(json!({"decision":if change {"deny"} else {"continue"}}))
        }),
        own().on("approval::evaluate", |q| {
            let held = q["function_id"] == ADD;
            Ok(json!({"verdict":if held {"needs_approval"} else {"allow"}}))
        }),
        own().on("approval::evaluate", |_| Ok(json!({"verdict":"deny"}))),
        own().on("engine::observers::list", |_| Ok(json!({"observers":[]}))),
    ] {
        assert!(
            legacy_run(&bus, &offering(), "s", &add(json!({})))
                .await
                .is_err()
        );
        assert!(!ran(&bus));
    }
    for input in [
        json!({"url":"secret://BOOKS_KEY"}),
        json!({"nested":[{"note":"SECRET://BOOKS_KEY"}]}),
        json!({"url":"env://BOOKS_KEY"}),
        json!({"headers":{"secret://BOOKS_KEY":"x"}}),
        json!({"body":r#"{"url":"secret:\/\/BOOKS_KEY"}"#}),
        json!({"body":r#"{"url":"secret:\u002f\u002fBOOKS_KEY"}"#}),
        json!({"body":r#"send {"url":"secret:\u002F\u002FBOOKS_KEY"}"#}),
    ] {
        let bus = own();
        let why = legacy_run(&bus, &offering(), "s", &add(input))
            .await
            .unwrap_err();
        assert!(why.contains("Nothing ran."), "{why}");
        assert!(bus.calls().is_empty());
    }
}

#[tokio::test]
async fn a_client_held_to_a_list_gets_a_change_only_when_it_is_on_it() {
    for (functions, expected) in [(json!([ADD]), true), (json!(["books::list"]), false)] {
        let grant = Grant::from_client(&json!({"functions":functions})).unwrap();
        let bus = with(json!({}));
        let answer = tools::run(&bus, &offering(), &grant, "s", &add(json!({}))).await;
        assert_eq!(answer.is_ok(), expected);
        assert_eq!(ran(&bus), expected);
    }
}

#[tokio::test]
async fn search_says_what_can_change_something() {
    let bus = base().on("engine::functions::info", |_| {
        Ok(json!({"functions":[row(), change(Value::Null)]}))
    });
    let query = json!({"name":"search","arguments":{"namespace":"books"}});
    let found = legacy_run(&bus, &offering(), "s", &query).await.unwrap();
    let marks = found["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (item["function_id"].clone(), item["read_only"].clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        marks,
        [
            (json!("books::list"), json!(true)),
            (json!(ADD), json!(false))
        ]
    );
}

#[test]
fn only_a_server_that_offers_changes_says_that_a_call_can_make_one() {
    let hint = |policy: &Policy, name: &str| {
        let tools = tools::list(policy, &Grant::Legacy);
        let tools = tools["tools"].as_array().unwrap().clone();
        let tool = tools.into_iter().find(|tool| tool["name"] == name);
        tool.unwrap()["annotations"]["readOnlyHint"].clone()
    };
    assert_eq!(hint(&policy(), "call"), true);
    assert_eq!(hint(&offering(), "call"), false);
    assert_eq!(hint(&offering(), "search"), true);
}

#[tokio::test]
async fn a_failure_says_why_and_whether_a_change_may_have_happened() {
    let why = "title is\nmissing, sent with Bearer abcdefghijklmnop1234";
    let lost = with(json!({})).on(ADD, move |_| Err(BusError::new("invalid_input", why)));
    let said = legacy_run(&lost, &offering(), "s", &add(json!({})))
        .await
        .unwrap_err();
    assert_eq!(
        said,
        "It may have run, or still run: check before trying again. invalid_input: title is missing, sent with Bearer [withheld]"
    );
    // As a worker's own failure arrives: JSON text behind the code.
    let json = r#"{"_tag":"Refused","access_token":"abc123","status":401}"#;
    let refused = with(json!({})).on(ADD, move |_| Err(BusError::new("http_401", json)));
    let said = legacy_run(&refused, &offering(), "s", &add(json!({})))
        .await
        .unwrap_err();
    assert!(!said.contains("abc123"), "{said}");
    assert!(said.contains(r#""_tag":"Refused""#), "{said}");
    assert!(said.contains(r#""status":401"#), "{said}");
    let read = base().on("books::list", |_| Err(BusError::new("TIMEOUT", "too slow")));
    let said = legacy_run(&read, &offering(), "s", &request())
        .await
        .unwrap_err();
    assert_eq!(said, "Failed or timed out. TIMEOUT: too slow");
}

#[test]
fn only_the_credential_is_taken_out_of_an_answer() {
    let pem = "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----";
    for (given, expected) in [
        (
            json!({"items":[{"name":"a","access_token":"x"}],"token":null,"password":true}),
            json!({"items":[{"name":"a","access_token":"[withheld]"}],"token":null,"password":true}),
        ),
        (
            json!("bearer bonds, and Authorization: Bearer abcdefghijklmnop1234, then more"),
            json!("bearer bonds, and Authorization: Bearer [withheld], then more"),
        ),
        (
            json!(format!("before {pem} after")),
            json!("before [withheld] after"),
        ),
        (
            json!("Bearer 12|abcdefghijkl and bearer 'user:long-secret', done"),
            json!("Bearer [withheld] and bearer [withheld]', done"),
        ),
        (
            json!(r#"say \"Bearer \"abcdefghijkl\" or Bearer <abcdefghijkl>"#),
            json!(r#"say \"Bearer [withheld]\" or Bearer [withheld]>"#),
        ),
        (
            json!({"aws":{"secret_access_key":"x","session_token":"y"},"auth_token":"z","x-api-key":"k","signing_secret":"s","passwd":"p"}),
            json!({"aws":{"secret_access_key":"[withheld]","session_token":"[withheld]"},"auth_token":"[withheld]","x-api-key":"[withheld]","signing_secret":"[withheld]","passwd":"[withheld]"}),
        ),
        (
            json!({"headers":[{"name":"Authorization","value":"Basic dTpw"},{"name":"Accept","value":"text/html"}],"env":[{"key":"API_KEY","value":"x"}]}),
            json!({"headers":[{"name":"Authorization","value":"[withheld]"},{"name":"Accept","value":"text/html"}],"env":[{"key":"API_KEY","value":"[withheld]"}]}),
        ),
        (
            json!("GET /\nAuthorization: Basic dTpw\nCookie: sid=abc; b=c\nAccept: */*"),
            json!("GET /\nAuthorization: Basic [withheld]\nCookie: sid=[withheld]\nAccept: */*"),
        ),
        (
            json!("A cookie: small, sweet. Set the Authorization: header yourself."),
            json!("A cookie: small, sweet. Set the Authorization: header yourself."),
        ),
        (
            json!("curl -H 'Authorization: Basic dTpw' -b 'Cookie: a=b; c=d' https://example.com"),
            json!(
                "curl -H 'Authorization: Basic [withheld]' -b 'Cookie: a=[withheld]' https://example.com"
            ),
        ),
        (
            json!("Authorization: Digest username=\"u\", response=\"abc\", then more"),
            json!("Authorization: Digest [withheld], then more"),
        ),
        (
            json!("Cookie: sid=\"abcdef123456\""),
            json!("Cookie: sid=[withheld]"),
        ),
        (
            json!("Cookie: a=1; sid=\"abcdef123456\"; b=2\nAccept: */*"),
            json!("Cookie: a=[withheld]\nAccept: */*"),
        ),
        (
            json!("Authorization: Token token=\"abcdef123456\""),
            json!("Authorization: Token [withheld]"),
        ),
        (
            json!({"Name":"Authorization","Value":"Basic dTpw"}),
            json!({"Name":"Authorization","Value":"[withheld]"}),
        ),
    ] {
        assert_eq!(credentials::redact(given), Some(expected));
    }
}

#[test]
fn json_text_inside_an_answer_is_searched_too() {
    let inner = |v: Value| json!({"text":v.to_string()});
    assert_eq!(
        credentials::redact(inner(json!({"password":"x","note":"kept"}))),
        Some(inner(json!({"password":"[withheld]","note":"kept"})))
    );
    let twice = |v: Value| inner(inner(v));
    assert_eq!(
        credentials::redact(twice(json!([{"token":"x"}]))),
        Some(twice(json!([{"token":"[withheld]"}])))
    );
    assert_eq!(
        credentials::redact(inner(json!(["-----BEGIN PRIVATE KEY-----", "MIIE"]))),
        None
    );
    // Text without a credential keeps its spaces, numbers and the order of its fields.
    for text in [
        r#"{ "b": 1.10,  "a": [ ] }"#,
        "{not json",
        "[1, 2",
        "fn f() { [0][0] }",
        r#"{"cookies": "are fine"}"#,
    ] {
        assert_eq!(credentials::redact(json!(text)), Some(json!(text)));
    }
    for (text, expected) in [
        (
            "a { b\n{\"token\":\"x\"}\n{ \"n\": 1 }\n",
            "a { b\n{\"token\":\"[withheld]\"}\n{ \"n\": 1 }\n",
        ),
        (
            r#"said {"password":"x","n":[1]}, then ü"#,
            r#"said {"n":[1],"password":"[withheld]"}, then ü"#,
        ),
        (
            r#"{"Bearer abcdefgh1":"x","password":"p"}"#,
            r#"{"Bearer [withheld]":"x","password":"[withheld]"}"#,
        ),
        (
            r#"{"password":"x","password":""}"#,
            r#"{"password":"[withheld]","password":""}"#,
        ),
        (
            r#"{"api_key": "x\"y", "n": [1"#,
            r#"{"api_key": "[withheld]", "n": [1"#,
        ),
        (
            r#"{"n":1,"password":"hunter2 cut o"#,
            r#"{"n":1,"password":"[withheld]""#,
        ),
        (
            r#""{\"password\":\"x\",\"n\":\"kept\"}""#,
            r#""{\"password\":\"[withheld]\",\"n\":\"kept\"}""#,
        ),
        (
            r#"{"log":"Cookie: a=b","token":"x","z":"kept"}"#,
            r#"{"log":"Cookie: a=[withheld]","token":"[withheld]","z":"kept"}"#,
        ),
    ] {
        assert_eq!(credentials::redact(json!(text)), Some(json!(expected)));
    }
}

/// A server that is told to stop at once, with one call under way.
async fn stopping(
    longest: Duration,
    client: impl AsyncFnOnce(std::net::SocketAddr),
    place_freed: bool,
) -> Duration {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(tokio::sync::Semaphore::new(REQUESTS as usize));
    let place = requests.clone().acquire_owned().await.unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let app = Router::new().route("/mcp", any(|| async { "" }));
    let server = tokio::spawn(async move {
        let stopped = async {
            let _ = stopped.await;
        };
        serve_until(listener, app, &requests, longest, stopped).await
    });
    client(address).await;
    let before = Instant::now();
    stop.send(()).unwrap();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        if place_freed {
            drop(place);
        } else {
            std::mem::forget(place);
        }
    });
    server.await.unwrap().unwrap();
    before.elapsed()
}

#[tokio::test]
async fn a_server_that_stops_waits_for_a_call_whose_client_hung_up() {
    let took = stopping(Duration::from_secs(20), async |_| {}, true).await;
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(20), "{took:?}");
}

#[tokio::test]
async fn a_server_that_stops_waits_neither_for_a_stuck_call_nor_a_stuck_connection() {
    let longest = Duration::from_millis(500);
    let took = stopping(longest, async |_| {}, false).await;
    assert!(
        took >= longest && took < Duration::from_secs(10),
        "{took:?}"
    );
    // Half a request: axum would wait for the rest of it for good.
    let mut open = None;
    let half = async |address| {
        use tokio::io::AsyncWriteExt;
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"POST /mcp HTTP/1.1\r\nHost:")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        open = Some(stream);
    };
    let took = stopping(longest, half, true).await;
    assert!(
        took >= longest && took < Duration::from_secs(10),
        "{took:?}"
    );
    drop(open);
}

#[cfg(unix)]
#[tokio::test]
async fn a_supervisors_signal_stops_the_server() {
    use tokio::signal::unix::{SignalKind, signal};
    // Its own handler first, so the signal never ends the test process.
    let _own = signal(SignalKind::terminate()).unwrap();
    let waiting = tokio::spawn(stopped());
    let pid = std::process::id().to_string();
    for _ in 0..100 {
        if waiting.is_finished() {
            return;
        }
        let sent = std::process::Command::new("kill")
            .args(["-TERM", &pid])
            .status();
        assert!(sent.unwrap().success());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still serving after SIGTERM");
}

/// What the server logs, kept in memory.
#[derive(Clone, Default)]
struct Log(Arc<std::sync::Mutex<Vec<u8>>>);
impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl Log {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

#[tokio::test]
async fn a_change_is_on_record_before_it_runs() {
    let log = Log::default();
    let written = log.clone();
    // The second one only has to exist: with a single subscriber, tracing asks
    // the thread that reaches a line first, and a test beside this one has none.
    let quiet = tracing_subscriber::fmt().with_writer(std::io::sink);
    let _quiet = tracing::Dispatch::new(quiet.finish());
    let writer = tracing_subscriber::fmt().with_ansi(false);
    let kept = tracing::Dispatch::new(writer.with_writer(move || written.clone()).finish());
    let _guard = tracing::dispatcher::set_default(&kept);
    let seen = log.clone();
    let bus = with(json!({})).on(ADD, move |_| {
        let text = seen.text();
        let started = text
            .lines()
            .find(|line| line.contains("restricted call started"));
        let started = started.expect("a line before the call");
        assert!(
            started.contains("client_id=a") && started.contains(ADD),
            "{started}"
        );
        assert!(!text.contains("restricted tool request"), "{text}");
        Ok(json!({"id":"1"}))
    });
    let (server, key, sid) = server_with(bus).await;
    said(&server, &key, &sid, add(json!({"title":"PRIVATE"}))).await;
    let text = log.text();
    assert!(text.contains("restricted tool request"), "{text}");
    assert!(!text.contains("PRIVATE") && !text.contains(&key), "{text}");
}

#[test]
fn a_private_key_whose_end_is_elsewhere_withholds_the_whole_answer() {
    for given in [
        json!({"lines":["-----BEGIN PRIVATE KEY-----","MIIE","-----END PRIVATE KEY-----"]}),
        json!("cut -----BEGIN PGP PRIVATE KEY BLOCK-----\nabc"),
        json!("PRIVATE KEY-----\nabc"),
        json!([{"x":"---- BEGIN SSH2 ENCRYPTED PRIVATE KEY ----\nabc"}]),
        json!("PuTTY-User-Key-File-3: ssh-ed25519\nabc"),
        json!({"-----BEGIN PRIVATE KEY-----":"abc"}),
    ] {
        assert_eq!(credentials::redact(given.clone()), None, "{given}");
    }
}

/// A server with one client, its key and an open session.
async fn server_with(bus: FakeBus) -> (Arc<Server<FakeBus>>, String, String) {
    let key = "a1".repeat(32);
    let digest = format!("{:x}", Sha256::digest(key.as_bytes()));
    let bus = bus.on("accounts::clients", move |_| {
        Ok(json!({"clients":[{"id":"a","digest":digest}]}))
    });
    let server = Arc::new(Server {
        bus: Arc::new(bus),
        policy: offering(),
        sessions: Mutex::default(),
        authentication: Mutex::default(),
        accounts: Mutex::default(),
        requests: Arc::new(tokio::sync::Semaphore::new(4)),
        idle: Duration::from_secs(30),
        limit: 5,
    });
    let init = post(&server, &key, None, msg("initialize", json!({}))).await;
    let sid = one(init.headers(), SESSION_HEADER).unwrap().to_owned();
    (server, key, sid)
}

async fn said(server: &Arc<Server<FakeBus>>, key: &str, sid: &str, params: Value) -> String {
    let answer = post(server, key, Some(sid), msg("tools/call", params)).await;
    let body = to_bytes(answer.into_body(), 1 << 20).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    body["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn a_change_that_ran_never_looks_like_one_that_did_not() {
    let key = "a1".repeat(32);
    type Answer = Result<Value, BusError>;
    let cases: [(Answer, &str); 5] = [
        (
            Ok(json!({"echo":key})),
            "It ran. Sensitive result withheld.",
        ),
        (
            Ok(json!("-----BEGIN PRIVATE KEY-----")),
            "It ran. Sensitive result withheld.",
        ),
        (
            Ok(json!("x".repeat(100_001))),
            "It ran. Result too large. Ask for less.",
        ),
        (
            Ok(json!("{\"a\":".repeat(300_000))),
            "It ran. Result too large. Ask for less.",
        ),
        (
            Err(BusError::new("odd", key.clone())),
            "It may have run, or still run: check before trying again.",
        ),
    ];
    for (answer, expected) in cases {
        let bus = with(json!({})).on(ADD, move |_| answer.clone());
        let (server, key, sid) = server_with(bus).await;
        assert_eq!(said(&server, &key, &sid, add(json!({}))).await, expected);
    }
}

#[tokio::test]
async fn a_schema_keeps_the_fields_it_describes() {
    let bus = base().on("engine::functions::info", |_| {
        let mut item = change(json!({}));
        item["request_schema"] = json!({"properties":{"password":{"type":"string"}}});
        Ok(item)
    });
    let (server, key, sid) = server_with(bus).await;
    let describe = json!({"name":"describe","arguments":{"function_id":ADD}});
    let text = said(&server, &key, &sid, describe).await;
    assert!(text.contains(r#""password":{"type":"string"}"#), "{text}");
}
