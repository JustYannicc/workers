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
            json!("GET /\nAuthorization: Basic [withheld]\nCookie: sid= [withheld]\nAccept: */*"),
        ),
        (
            json!("A cookie: small, sweet. Set the Authorization: header yourself."),
            json!("A cookie: small, sweet. Set the Authorization: header yourself."),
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
    // Text without a credential keeps its spaces and the order of its fields.
    for text in [r#"{ "b": 1,  "a": [ ] }"#, "{not json", "[1, 2"] {
        assert_eq!(credentials::redact(json!(text)), Some(json!(text)));
    }
}

/// A call that hangs in its function until the test lets it go.
#[tokio::test]
async fn a_server_that_stops_waits_for_a_call_whose_client_hung_up() {
    let requests = Arc::new(tokio::sync::Semaphore::new(REQUESTS as usize));
    let place = requests.clone().acquire_owned().await.unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let call = tokio::spawn({
        let done = done.clone();
        async move {
            tokio::task::yield_now().await;
            done.store(true, Ordering::SeqCst);
            drop(place);
        }
    });
    finish(&requests, 30).await;
    assert!(done.load(Ordering::SeqCst));
    call.await.unwrap();
}

#[tokio::test]
async fn a_server_that_stops_waits_no_longer_than_a_call_may_take() {
    let requests = tokio::sync::Semaphore::new(REQUESTS as usize);
    let _place = requests.acquire().await.unwrap();
    // Would never return if it waited for the place.
    finish(&requests, 0).await;
    assert_eq!(requests.available_permits(), REQUESTS as usize - 1);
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
    let cases: [(Answer, &str); 4] = [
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
