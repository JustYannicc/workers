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
        own().on("policy::guard", |_| Ok(json!({"decision":"deny"}))),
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
        "It may have run: check before trying again. invalid_input: title is missing, sent with Bearer [withheld]"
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
            json!("cut -----BEGIN PGP PRIVATE KEY BLOCK-----\nabc"),
            json!("cut [withheld]"),
        ),
        (
            json!("x ---- BEGIN SSH2 ENCRYPTED PRIVATE KEY ----\nabc"),
            json!("x [withheld]"),
        ),
        (
            json!("x PuTTY-User-Key-File-3: ssh-ed25519\nabc"),
            json!("x [withheld]"),
        ),
    ] {
        assert_eq!(tools::redact(given), expected);
    }
}
