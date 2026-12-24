//! What an agent gets to see of the harness's answers.

use super::*;
use std::time::Duration;

fn call(id: u64, name: &str, arguments: Value) -> Value {
    msg(
        id,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    )
}

fn send_mail() -> Value {
    json!({ "function": "mail::send", "description": "Send it", "payload": { "to": "a" } })
}

/// A server whose harness answers `function` with `answer`, and a session.
async fn answering(
    client: &str,
    function: &str,
    answer: Result<Value, BusError>,
) -> (Arc<Server<FakeBus>>, String) {
    let bus = harness(&[&key(1)]).0.on(function, move |_| answer.clone());
    let server = Server::new(Arc::new(bus), PORT);
    let session = open(&server, &key(1), client).await;
    (server, session)
}

async fn result(answer: Result<Value, BusError>) -> (bool, String) {
    let (server, session) = answering("x", "harness::tools::call", answer).await;
    let result = &rpc(&server, &key(1), &session, call(1, "iii_call", send_mail())).await["result"];
    (
        result["isError"].as_bool().unwrap(),
        result["content"][0]["text"].as_str().unwrap().to_owned(),
    )
}

fn sent(server: &Server<FakeBus>, function: &str) -> Vec<Value> {
    let calls = server.bus.calls().into_iter();
    calls
        .filter(|(id, _)| id == function)
        .map(|(_, input)| input)
        .collect()
}

#[tokio::test]
async fn a_call_carries_the_digest_and_one_id_per_request() {
    let done = json!({ "status": "done", "is_error": false, "content": [{ "type": "text", "text": "hi" }] });
    let (server, session) = answering("x", "harness::tools::call", Ok(done)).await;
    // Sent twice under one id, as a client does that lost the answer.
    for id in [1, 1, 2] {
        let answer = rpc(
            &server,
            &key(1),
            &session,
            call(id, "iii_call", send_mail()),
        )
        .await;
        assert_eq!(answer["result"]["content"][0]["text"], "hi");
    }
    let calls = sent(&server, "harness::tools::call");
    assert_eq!(calls[0]["key_digest"], digest(&key(1)));
    assert_eq!(calls[0]["function_id"], "mail::send");
    assert_eq!(calls[0]["arguments"], json!({ "to": "a" }));
    assert_eq!(calls[0]["description"], "Send it");
    assert!(calls[0].get("namespace").is_none());
    assert_eq!(calls[0]["call_id"], calls[1]["call_id"]);
    assert_ne!(calls[0]["call_id"], calls[2]["call_id"]);

    let other = open(&server, &key(1), "x").await;
    rpc(&server, &key(1), &other, call(1, "iii_call", send_mail())).await;
    let calls = sent(&server, "harness::tools::call");
    assert_ne!(calls[0]["call_id"], calls[3]["call_id"]);
}

#[tokio::test]
async fn a_refusal_is_a_tool_error_with_its_reason() {
    let denied = json!({ "status": "denied", "reason": "Mail is off in this chat." });
    assert_eq!(
        result(Ok(denied)).await,
        (true, "Refused. Mail is off in this chat.".into())
    );
}

#[tokio::test]
async fn between_turns_the_key_is_good_and_the_call_says_why_not() {
    let (error, text) = result(Err(rejected("chat_key.no_turn"))).await;
    assert!(error && text.contains("no running turn"), "{text}");

    let bus = FakeBus::new().on("harness::chat-key::check", |_| {
        Err(rejected("chat_key.no_turn"))
    });
    let server = Server::new(Arc::new(bus), PORT);
    let session = open(&server, &key(1), "x").await;
    rpc(&server, &key(1), &session, msg(1, "tools/list", json!({}))).await;
}

#[tokio::test]
async fn an_unclear_end_never_tells_the_agent_to_call_again() {
    for answer in [
        Err(BusError::new("ERROR", "timed out")),
        Ok(json!({ "status": "new" })),
    ] {
        let (error, text) = result(answer).await;
        assert!(error && text.contains("may have run"), "{text}");
        assert!(text.contains("iii_result with call_id \"mcp_"), "{text}");
    }
}

/// What `iii_result` says to an answer of the harness.
async fn asked_again(answer: Result<Value, BusError>) -> String {
    let (server, session) = answering("x", "harness::tools::result", answer).await;
    let again = call(1, "iii_result", json!({ "call_id": "c1" }));
    let result = &rpc(&server, &key(1), &session, again).await["result"];
    assert_eq!(result["isError"], true);
    result["content"][0]["text"].as_str().unwrap().to_owned()
}

/// The harness lets a running function finish when its turn ends, and only
/// drops the answer.
#[tokio::test]
async fn nobody_is_told_that_nothing_ran() {
    let missing = || {
        BusError::new(
            "function_not_found",
            "Function harness::tools::call not found in namespace default.",
        )
    };
    for error in [
        rejected("chat_key.no_turn"),
        rejected("chat_key.refused"),
        missing(),
        BusError::new("ERROR", "timed out"),
    ] {
        for text in [
            asked_again(Err(error.clone())).await,
            result(Err(error)).await.1,
        ] {
            assert!(text.contains("may have run"), "{text}");
            assert!(!text.contains("nothing ran"), "{text}");
        }
    }
    let denied = json!({ "status": "denied", "reason": "" });
    assert_eq!(result(Ok(denied)).await.1, "Refused.");
    // Of a call that was just sent, this would say that it was never made.
    let lost = result(Err(rejected("tools.unknown_call"))).await.1;
    assert!(lost.contains("may have run"), "{lost}");
}

#[tokio::test]
async fn a_call_id_that_cannot_be_right_is_not_asked_for_again() {
    assert_eq!(
        asked_again(Err(rejected("tools.unknown_call"))).await,
        "No."
    );
    let invalid = BusError::new(
        "invocation_failed",
        "handler error: harness/invalid_request: call_id takes letters",
    );
    assert_eq!(asked_again(Err(invalid)).await, "call_id takes letters");
}

#[tokio::test]
async fn the_person_who_decides_gets_the_whole_reason_or_the_agent_an_error() {
    let done = json!({ "status": "done", "is_error": false, "content": [] });
    let (server, session) = answering("x", "harness::tools::call", Ok(done)).await;
    for (id, length) in [(1, 2_000), (2, 2_001)] {
        // Counted in characters, not in bytes.
        let reason = "é".repeat(length);
        let arguments = json!({ "function": "a::b", "description": reason });
        let answer = rpc(&server, &key(1), &session, call(id, "iii_call", arguments)).await;
        let calls = sent(&server, "harness::tools::call");
        assert_eq!(calls.len(), 1);
        if length == 2_000 {
            assert_eq!(calls[0]["description"], reason);
        } else {
            assert_eq!(answer["result"]["isError"], true);
            let text = answer["result"]["content"][0]["text"].as_str().unwrap();
            assert!(text.contains("at most 2000 characters"), "{text}");
        }
    }
}

#[tokio::test]
async fn a_waiting_call_is_picked_up_with_iii_result() {
    let waiting = json!({ "status": "waiting", "call_id": "c1" });
    let (bus, _) = harness(&[&key(1)]);
    let bus = bus
        .on("harness::tools::call", move |_| Ok(waiting.clone()))
        .on("harness::tools::result", |q| {
            assert_eq!(q["call_id"], "c1");
            Ok(json!({ "status": "done", "is_error": true, "content": [{ "type": "text", "text": "full" }] }))
        });
    let server = Server::new(Arc::new(bus), PORT);
    let session = open(&server, &key(1), "x").await;
    let answer = rpc(&server, &key(1), &session, call(1, "iii_call", send_mail())).await;
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(answer["result"]["isError"], false);
    assert!(text.contains("iii_result with call_id \"c1\""), "{text}");
    let done = call(2, "iii_result", json!({ "call_id": "c1" }));
    let done = rpc(&server, &key(1), &session, done).await;
    assert_eq!(done["result"]["isError"], true);
    assert_eq!(done["result"]["content"][0]["text"], "full");
}

#[tokio::test]
async fn a_request_waits_less_than_a_minute() {
    let waiting = json!({ "status": "waiting", "call_id": "c1" });
    let (server, session) = answering("x", "harness::tools::call", Ok(waiting)).await;
    rpc(&server, &key(1), &session, call(1, "iii_call", send_mail())).await;
    let wait = sent(&server, "harness::tools::call")[0]["wait_ms"].as_u64();
    assert!(wait.is_some_and(|ms| ms <= 50_000), "{wait:?}");
}

#[tokio::test]
async fn blocks_become_what_mcp_calls_them() {
    let resource = json!({ "type": "file", "attachment_id": "f1", "name": "a.pdf" });
    let done = json!({ "status": "done", "is_error": false, "content": [
        { "type": "text", "text": "Here" },
        { "type": "image", "mime": "image/png", "data": "AAAA", "attachment_id": "i1" },
        { "type": "image", "data": "no mime" },
        resource,
    ] });
    let (server, session) = answering("x", "harness::tools::call", Ok(done)).await;
    let answer = rpc(&server, &key(1), &session, call(1, "iii_call", send_mail())).await;
    let content = answer["result"]["content"].as_array().unwrap();
    assert_eq!(content[0], json!({ "type": "text", "text": "Here" }));
    assert_eq!(
        content[1],
        json!({ "type": "image", "mimeType": "image/png", "data": "AAAA" })
    );
    // Without a form in MCP the agent still gets to read it.
    assert_eq!(content[2]["type"], "text");
    assert_eq!(content[3]["type"], "text");
    let kept = content[3]["text"].as_str().unwrap();
    assert_eq!(serde_json::from_str::<Value>(kept).unwrap(), resource);
}

#[tokio::test]
async fn the_instructions_name_the_servers_a_chat_may_use() {
    async fn hello(answer: Result<Value, BusError>) -> String {
        let bus = harness(&[&key(1)])
            .0
            .on("harness::tools::search", move |q| {
                assert_eq!(q["query"], "");
                answer.clone()
            });
        let server = Server::new(Arc::new(bus), PORT);
        let hello = msg(0, "initialize", json!({}));
        let (status, text) = send(&server, request(&key(1), None, &hello)).await;
        assert_eq!(status, 200);
        let result = &serde_json::from_str::<Value>(&text).unwrap()["result"];
        assert_eq!(result["serverInfo"]["name"], "iii-chat");
        result["instructions"].as_str().unwrap().to_owned()
    }
    let named = hello(Ok(json!({ "servers": ["linear", "notion", "a\nb", ""] }))).await;
    assert!(
        named.ends_with(" Connected servers: linear, notion."),
        "{named}"
    );
    for answer in [
        Err(rejected("chat_key.no_turn")),
        Ok(json!({ "servers": [] })),
        Ok(json!({ "functions": [] })),
    ] {
        let text = hello(answer).await;
        assert!(
            text.contains("iii_search") && !text.contains("servers"),
            "{text}"
        );
    }
}

#[tokio::test]
async fn described_functions_become_tools_with_their_own_schema() {
    let schema = json!({
        "type": "object", "$defs": { "A": { "enum": [1, null] } },
        "properties": { "to": { "$ref": "#/$defs/A", "description": "é" } }, "required": ["to"]
    });
    let contract = |id: &str, schema: &Value| {
        json!({ "function_id": id, "namespace": "default", "description": "Does it",
                "request_schema": schema, "response_schema": { "type": "null" } })
    };
    let contracts = json!({ "functions": [
        contract("mail::send", &schema), contract("mail::any", &json!({ "type": "string" })),
        contract("mail::one", &json!({ "type": "object", "oneOf": [{ "required": ["to"] }] })),
    ] });
    let describe = |id| call(id, "iii_describe", json!({ "functions": ["mail::send"] }));
    for (client, listed) in [("claude-code", 5), ("codex-mcp-client", 4)] {
        let (server, session) =
            answering(client, "harness::tools::describe", Ok(contracts.clone())).await;
        let mut first = request(&key(1), Some(&session), &describe(1));
        first
            .headers_mut()
            .insert("accept", "text/event-stream".parse().unwrap());
        let (_, stream) = send(&server, first).await;
        // The notice comes before the answer, and only if the list changed.
        assert_eq!(
            stream.contains("tools/list_changed"),
            listed == 5,
            "{stream}"
        );
        let again = rpc(&server, &key(1), &session, describe(2)).await;
        let text = again["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), contracts);

        let list = rpc(&server, &key(1), &session, msg(3, "tools/list", json!({}))).await;
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), listed);
        if let Some(tool) = tools.get(4) {
            assert_eq!(tool["name"], "mail__send");
            assert_eq!(tool["inputSchema"].to_string(), schema.to_string());
            rpc(
                &server,
                &key(1),
                &session,
                call(4, "mail__send", json!({ "to": 1 })),
            )
            .await;
            let sent = &sent(&server, "harness::tools::call")[0];
            assert_eq!(sent["function_id"], "mail::send");
            assert_eq!(sent["arguments"], json!({ "to": 1 }));
            assert!(sent.get("namespace").is_none());
        }
    }
}

#[tokio::test]
async fn a_function_of_another_namespace_is_described_and_called_there() {
    let contract = json!({ "functions": [
        { "function_id": "mail::send", "request_schema": { "type": "object" } }
    ] });
    let (server, session) =
        answering("claude-code", "harness::tools::describe", Ok(contract)).await;
    let ids = json!({ "functions": ["mail::send"], "namespace": "orders" });
    rpc(&server, &key(1), &session, call(1, "iii_describe", ids)).await;
    let asked = &sent(&server, "harness::tools::describe")[0];
    assert_eq!(asked["namespace"], "orders");
    assert_eq!(asked["function_ids"], json!(["mail::send"]));

    let list = rpc(&server, &key(1), &session, msg(2, "tools/list", json!({}))).await;
    let name = list["result"]["tools"][4]["name"].as_str().unwrap();
    assert_ne!(name, "mail__send", "that is the one without a namespace");
    rpc(&server, &key(1), &session, call(3, name, json!({}))).await;
    let called = &sent(&server, "harness::tools::call")[0];
    assert_eq!(called["function_id"], "mail::send");
    assert_eq!(called["namespace"], "orders");
}

#[tokio::test]
async fn bad_arguments_reach_no_function() {
    let (server, session) = answering("x", "harness::tools::call", Ok(json!({}))).await;
    for (name, arguments) in [
        ("iii_call", json!({ "function": "a::b" })),
        (
            "iii_call",
            json!({ "function": "a::b", "description": "d", "to": "a" }),
        ),
        (
            "iii_call",
            json!({ "function": "a::b", "description": "d", "payload": "x" }),
        ),
        ("iii_describe", json!({ "functions": [] })),
        ("iii_describe", json!({ "functions": [1] })),
        ("iii_search", json!({})),
        ("mail__send", json!({})),
    ] {
        let answer = rpc(&server, &key(1), &session, call(1, name, arguments)).await;
        assert_eq!(answer["result"]["isError"], true, "{answer}");
    }
    let calls = server.bus.calls().into_iter().map(|(id, _)| id);
    let others: Vec<String> = calls
        .filter(|id| id != "harness::chat-key::check")
        .collect();
    // The one of `initialize`, for the instructions.
    assert_eq!(others, ["harness::tools::search"]);
}

#[tokio::test(start_paused = true)]
async fn a_long_call_starts_its_answer_at_once_and_reports_progress() {
    let work = |seconds| async move {
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        Done {
            rpc: json_rpc_success(JsonRpcResponseId::Null, json!("done")),
            tools_changed: false,
        }
    };
    let read = |response: Response| async {
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    };
    let text = read(reply::stream(work(40), Some(json!("p1")))).await;
    assert!(text.starts_with(": waiting\n\n"), "{text}");
    assert_eq!(text.matches("notifications/progress").count(), 2, "{text}");
    assert!(text.contains("\"progressToken\":\"p1\"") && text.contains("\"progress\":15"));
    assert!(text.trim_end().ends_with("\"result\":\"done\"}"), "{text}");
    let silent = read(reply::stream(work(40), None)).await;
    assert!(!silent.contains("progress"), "{silent}");
}
