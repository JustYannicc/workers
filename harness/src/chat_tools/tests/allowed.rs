//! What a chat may call, see and reach.
use super::*;
use crate::chat_key::tests::{adapter, connection, set_key};
use crate::clients::engine::FunctionDescriptor;
use crate::types::turn::FunctionPolicy;

async fn change(stack: &Stack, change: impl FnOnce(&mut ExtTurnRecord)) {
    let live = stack.record("s1").await;
    let mut next = live.clone();
    change(&mut next);
    ext_turn::swap_record(&stack.deps, Some(&live), Some(&next))
        .await
        .unwrap();
}

async fn set_functions(stack: &Stack, functions: Option<Value>, parent: Option<&str>) {
    let functions = functions.map(|f| serde_json::from_value::<FunctionPolicy>(f).unwrap());
    change(stack, |turn| {
        turn.functions = functions;
        turn.parent_session_id = parent.map(str::to_string);
    })
    .await;
}

// Prevents: a chat past its own function policy, and a sub-agent with more
// than its parent when nothing says what the parent gave it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_chats_policy_decides_and_a_sub_agent_without_one_has_nothing() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    assert!(is_done(&exec(&stack, "default", 5_000).await.unwrap()));
    set_functions(&stack, Some(json!({ "allow": ["web::*"] })), None).await;
    let denied = reason(exec(&stack, "own", 5_000).await.unwrap());
    assert!(denied.contains("dispatch policy"), "{denied}");
    set_functions(&stack, None, Some("parent")).await;
    reason(exec(&stack, "child", 5_000).await.unwrap());
    set_functions(
        &stack,
        Some(json!({ "allow": ["shell::*"] })),
        Some("parent"),
    )
    .await;
    assert!(is_done(&exec(&stack, "given", 5_000).await.unwrap()));
    assert_eq!(ran(&stack), 2);
}

// Prevents: a person's allow running what the chat may no longer call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_release_checks_the_policy_again() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    assert_eq!(exec(&stack, "c1", 300).await.unwrap(), waiting("c1"));
    let policy = json!({ "allow": ["*"], "deny": ["shell::*"] });
    set_functions(&stack, Some(policy), None).await;
    decide(&stack, "c1", &turn, true).await;
    let denied = reason(ask_again(&stack, "c1").await.unwrap());
    assert!(denied.contains("dispatch policy"), "{denied}");
    assert_eq!(ran(&stack), 0);
}

// Prevents: an agent's send that reads as a person's. Others recognise it by
// the chat stamped on the call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_send_is_stamped_with_the_chat_of_the_key() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    let of_iii = json!({ "session_id": "s2", "harness": "iii", "metadata": {} });
    stack
        .data
        .lock()
        .unwrap()
        .sessions
        .insert("s2".into(), of_iii);
    answers(&stack, "harness::send", json!([{ "accepted": true }]));
    let send = json!({ "session_id": "s2", "message": "hello" });
    let send = request("c1", "harness::send", send);
    let answer = call(&stack.deps, send, &mcp()).await.unwrap();
    assert!(
        matches!(
            answer,
            Answer::Done {
                is_error: false,
                ..
            }
        ),
        "{answer:?}"
    );
    let data = stack.data.lock().unwrap();
    let calls = data.calls.iter().zip(&data.metadata_of_calls);
    let sent: Vec<_> = calls.filter(|((id, _), _)| id == "harness::send").collect();
    assert_eq!(sent.len(), 1);
    let ((_, payload), metadata) = sent[0];
    assert_eq!(payload["session_id"], "s2");
    assert_eq!(*metadata, crate::clients::engine::session_stamp("s1"));
}

// Prevents: an agent that may write public state, where the queue is, giving
// itself functions, a folder or another parent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rewritten_queue_row_changes_no_rights() {
    // What the message named counts. With that lost, and for a sub-agent,
    // whatever its message names, the last turn's does.
    for (parent, lost) in [(None, false), (None, true), (Some("parent"), false)] {
        let stack = ungated().await;
        let turn = chat_with_key(&stack, &digest('a')).await;
        set_functions(&stack, Some(json!({ "allow": ["shell::*"] })), parent).await;
        change(&stack, |turn| turn.cwd = Some("/last".into())).await;
        let send = json!({
            "session_id": "s1", "message": "later", "model": "m",
            "options": {
                "functions": { "allow": ["web::*"] },
                "metadata": { "fs_scope": { "root": "/named" } },
            },
        });
        let send = serde_json::from_value(send).unwrap();
        let sent = crate::functions::send::handle(&stack.deps, send).await;
        assert_eq!(sent.unwrap().queued, Some(true));
        {
            let mut data = stack.data.lock().unwrap();
            let rows = data.state.iter_mut();
            let mut rows = rows.filter(|((scope, _), _)| scope == crate::state::QUEUE_SCOPE);
            let (_, row) = rows.next().expect("the message waits");
            assert!(row["turn_opts"].get("functions").is_none(), "{row}");
            row["turn_opts"]["functions"] = json!({ "allow": ["*"], "deny": [] });
            row["turn_opts"]["cwd"] = json!("/");
            row["turn_opts"]["parent_session_id"] = json!("another");
            if lost {
                data.state.retain(|(scope, _), _| scope != kept::SCOPE);
            }
        }
        end_turn(&stack, &turn).await;
        let next = stack.record("s1").await;
        assert_ne!(next.turn_id, turn);
        let named = !lost && parent.is_none();
        let (allow, cwd) = match named {
            true => ("web::*", "/named"),
            false => ("shell::*", "/last"),
        };
        assert_eq!(next.functions.unwrap().allow, [allow]);
        assert_eq!(next.cwd.as_deref(), Some(cwd));
        assert_eq!(next.parent_session_id.as_deref(), parent);
        assert_eq!(next.model.as_deref(), Some("m"));
        // Nothing is left of a message that ran.
        let data = stack.data.lock().unwrap();
        let mut rows = data.state.iter();
        let left = rows.find(|((scope, _), _)| scope == kept::SCOPE);
        assert!(left.is_none_or(|(_, row)| row.is_null()), "{left:?}");
    }
}

// Prevents: a chat held to its folder that later leaves it or gets more
// functions, as iii's own held chats refuse.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_chat_held_to_its_folder_stays_held() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    let stack = ungated().await;
    foreign_session(&stack);
    connect_workers(&stack);
    let send = |options: Value| {
        let send = json!({ "session_id": "s1", "message": "go", "options": options });
        crate::functions::send::handle(&stack.deps, serde_json::from_value(send).unwrap())
    };
    let first = send(json!({
        "functions": { "allow": ["shell::*"] },
        "metadata": { "fs_scope": { "root": root, "boundary": "workspace" } },
    }));
    let first = first.await.unwrap().turn_id;
    set_key(&stack, "s1", &digest('a'), adapter())
        .await
        .unwrap();
    assert!(is_done(&exec(&stack, "c1", 5_000).await.unwrap()));
    let scope = &stack.calls("shell::exec")[0]["fs_scope"];
    assert_eq!(scope["boundary"], "workspace");
    assert_eq!(scope["root"], root);
    end_turn(&stack, &first).await;

    let elsewhere = send(json!({ "metadata": { "fs_scope": { "root": "/" } } })).await;
    assert!(matches!(elsewhere, Err(HarnessError::InvalidRequest(_))));
    send(json!({ "functions": { "allow": ["*"] } }))
        .await
        .unwrap();
    let next = stack.record("s1").await;
    assert_ne!(next.turn_id, first);
    assert!(next.held);
    assert_eq!(next.functions.unwrap().allow, ["shell::*"]);
    assert_eq!(next.cwd.as_deref(), Some(root));
}

/// An observer of the chat `s1` that calls `shell::exec`.
pub(super) fn observer_of_shell() -> crate::bindings::Binding {
    use crate::bindings::{Binding, BindingTarget, Lifecycle, OwnerScope};
    Binding {
        id: "sub_1".into(),
        observer_id: Some("sub_1".into()),
        source: None,
        owner: OwnerScope {
            session_id: "s1".into(),
            root_session_id: None,
        },
        target: BindingTarget::new("shell::exec"),
        conditions: vec![],
        lifecycle: Lifecycle {
            once: true,
            max_fires: None,
            expires_at: None,
        },
        capability: Some(FunctionPolicy {
            allow: vec!["*".into()],
            ..Default::default()
        }),
        dedup_key: None,
        fires: 0,
        claimed_at: None,
        created_at: 1,
    }
}

// Prevents: a call that an observer makes for the chat running outside its
// folder, or in one the observer's payload names.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_observers_call_keeps_to_the_chats_folder() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    change(&stack, |turn| turn.cwd = Some("/work".into())).await;
    answers(
        &stack,
        "approval::evaluate",
        json!([{ "verdict": "allow" }]),
    );
    let binding = observer_of_shell();
    for payload in [
        json!({ "command": "ls" }),
        json!({ "command": "ls", "fs_scope": { "root": "/", "grants": ["/"] } }),
    ] {
        let (sent, outcome) = crate::functions::observer_deliver::call_target(
            &stack.deps,
            &binding,
            "shell::exec",
            payload,
        )
        .await;
        outcome.unwrap();
        assert_eq!(sent["fs_scope"]["root"], "/work", "{sent}");
        assert_eq!(sent["fs_scope"]["grants"], json!([]), "{sent}");
    }
    let ran = stack.calls("shell::exec");
    assert_eq!(ran.len(), 2);
    assert!(ran.iter().all(|call| call["fs_scope"]["root"] == "/work"));
}

// Prevents: a chat somebody narrowed getting the default by a switch, also
// one that needed two tries; and a deleted chat leaving its policy behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_switch_keeps_the_chats_policy() {
    use crate::functions::on_session_deleted::{self, SessionDeletedEvent};
    let policy = |stack: &Stack| {
        let deps = stack.deps.clone();
        async move {
            let kept = kept::prior(&deps, "s1", None).await.unwrap();
            kept.and_then(|rights| rights.functions)
        }
    };
    let switch = || serde_json::from_value(json!({ "session_id": "s1", "harness": "acp-two" }));
    for narrowed in [true, false] {
        let stack = Stack::new().await.with_switch_workers().await;
        answers(&stack, "shell::exec", json!([{ "stdout": "ran" }]));
        let turn = chat_with_key(&stack, &digest('a')).await;
        if narrowed {
            set_functions(&stack, Some(json!({ "allow": ["web::*"] })), None).await;
        }
        end_turn(&stack, &turn).await;
        stack.data.lock().unwrap().fail_set_harness = true;
        let switched = crate::functions::switch::handle(&stack.deps, switch().unwrap()).await;
        assert!(switched.is_err());
        stack.data.lock().unwrap().fail_set_harness = false;
        crate::functions::switch::handle(&stack.deps, switch().unwrap())
            .await
            .unwrap();
        assert_eq!(policy(&stack).await.is_some(), narrowed);

        start(&stack, "go on").await;
        let next = stack.record("s1").await;
        assert_eq!(next.harness, "acp-two");
        assert_eq!(next.functions.is_some(), narrowed);
        set_key(&stack, "s1", &digest('a'), connection("w-two", "two"))
            .await
            .unwrap();
        let answer = exec(&stack, "c1", 5_000).await.unwrap();
        if narrowed {
            let denied = reason(answer);
            assert!(denied.contains("dispatch policy"), "{denied}");
        } else {
            assert!(is_done(&answer));
        }
        assert_eq!(ran(&stack), usize::from(!narrowed));

        let session_id = "s1".to_string();
        on_session_deleted::handle(&stack.deps, SessionDeletedEvent { session_id })
            .await
            .unwrap();
        assert_eq!(policy(&stack).await, None);
    }
}

// Prevents: the chat's policy in the answer of `harness::status`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_status_does_not_show_a_queued_messages_policy() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    let send = json!({
        "session_id": "s1", "message": "later", "model": "m",
        "options": { "functions": { "allow": ["web::*"] } },
    });
    let sent = crate::functions::send::handle(&stack.deps, serde_json::from_value(send).unwrap());
    assert_eq!(sent.await.unwrap().queued, Some(true));
    let status = serde_json::from_value(json!({ "session_id": "s1", "verbose": true })).unwrap();
    let status = ext_turn::status(&stack.deps, &status)
        .await
        .unwrap()
        .unwrap();
    let status = serde_json::to_value(status).unwrap();
    assert_eq!(status["queued"][0]["turn_opts"]["model"], "m");
    assert!(!status.to_string().contains("web::*"), "{status}");
}

// Prevents: a message widening what a sub-agent's parent gave it, and the
// policy reaching the worker that runs the agent.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_send_names_the_chats_functions_but_not_a_sub_agents() {
    let stack = ungated().await;
    let send = |functions: Value| {
        let mut send = json!({ "session_id": "s1", "message": "hello", "model": "m" });
        if !functions.is_null() {
            send["options"] = json!({ "functions": functions });
        }
        crate::functions::send::handle(&stack.deps, serde_json::from_value(send).unwrap())
    };
    let turn = chat_with_key(&stack, &digest('a')).await;
    end_turn(&stack, &turn).await;
    let named = send(json!({ "allow": ["web::*"] })).await.unwrap();
    let allowed = |record: ExtTurnRecord| record.functions.unwrap().allow;
    assert_eq!(allowed(stack.record("s1").await), ["web::*"]);
    end_turn(&stack, &named.turn_id).await;
    let kept = send(Value::Null).await.unwrap();
    assert_eq!(allowed(stack.record("s1").await), ["web::*"]);

    set_functions(&stack, Some(json!({ "allow": ["web::*"] })), Some("parent")).await;
    end_turn(&stack, &kept.turn_id).await;
    send(json!({ "allow": ["*"] })).await.unwrap();
    assert_eq!(allowed(stack.record("s1").await), ["web::*"]);
    for turn in stack.calls("acp-fake::harness::turn") {
        assert!(turn.get("functions").is_none());
    }
}

// Prevents: a shell call outside the chat's folder, or in one the agent names.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shell_call_runs_in_the_chats_folder() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    change(&stack, |turn| turn.cwd = Some("/work".into())).await;
    let forged = json!({ "command": "ls", "fs_scope": { "root": "/", "grants": ["/"] } });
    let forged = request("c1", "shell::exec", forged);
    assert!(is_done(&call(&stack.deps, forged, &mcp()).await.unwrap()));
    let scope = &stack.calls("shell::exec")[0]["fs_scope"];
    assert_eq!(scope["root"], "/work");
    assert_eq!(scope["grants"], json!([]));
}

// Prevents: a sub-agent of another harness, which has no iii turn to say so,
// binding a call it cannot remove.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sub_agents_observer_calls_nothing() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    let leaf = json!({ "allow": ["*"], "deny": ["harness::spawn"] });
    set_functions(&stack, Some(leaf), Some("parent")).await;
    let observe = json!({
        "function_id": "state::on-changed", "target": { "function_id": "web::fetch" },
        "filters": { "input.key": { "$eq": "k" } },
    });
    let observe = request("c1", "harness::observe", observe);
    let answer = call(&stack.deps, observe, &mcp()).await.unwrap();
    let Answer::Done {
        is_error, details, ..
    } = answer
    else {
        panic!("answered: {answer:?}");
    };
    assert!(is_error);
    let refused = details.to_string();
    assert!(refused.contains("a sub-agent cannot bind"), "{refused}");
}

pub(super) fn function(id: &str, description: &str) -> FunctionDescriptor {
    FunctionDescriptor {
        function_id: id.into(),
        namespace: "default".into(),
        description: Some(description.into()),
        parameters: None,
    }
}

// Prevents: search or describe showing what a call would refuse.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_and_describe_show_what_the_chat_may_call() {
    let stack = ungated().await;
    chat_with_key(&stack, &digest('a')).await;
    let functions = vec![
        function("shell::exec", "Run a command"),
        function("web::fetch", "Get a page. No command."),
        function("approval::resolve", "Decide on a command"),
        function("harness::spawn", "Start a sub-agent for a command"),
        function("cron::add", "Run a command on a schedule"),
        function("fp::pipe", "Run a command after another"),
        function("fp::batch", "Run a command and others"),
        function("mcp::notion::search", "Find a page"),
        function("mcp::linear::save_issue", "Save an issue"),
        function("mcp::linear::get_issue", "Get an issue"),
        function("mcp::hidden::get", "Denied to this chat"),
    ];
    crate::discovery::apply(&stack.deps.functions, functions).await;
    let policy = json!({ "allow": ["*"], "deny": ["cron::*", "mcp::hidden::*"] });
    set_functions(&stack, Some(policy), None).await;
    let search = |query: &str| {
        let req = SearchRequest {
            key_digest: Some(digest('a')),
            query: query.into(),
            limit: None,
        };
        let deps = stack.deps.clone();
        async move {
            let found = find::search(&deps, req, &mcp()).await.unwrap().functions;
            found.into_iter().map(|f| f.function_id).collect::<Vec<_>>()
        }
    };
    assert_eq!(search("Command").await, ["shell::exec", "web::fetch"]);
    assert_eq!(search("web command").await, ["web::fetch", "shell::exec"]);
    assert_eq!(search("nothing-like-it").await, Vec::<String>::new());

    let empty = SearchRequest {
        key_digest: Some(digest('a')),
        query: " ".into(),
        limit: None,
    };
    let empty = find::search(&stack.deps, empty, &mcp()).await.unwrap();
    assert!(empty.functions.is_empty());
    assert_eq!(empty.servers.unwrap(), ["linear", "notion"]);

    let info = json!([{ "functions": [
        { "function_id": "shell::exec", "namespace": "default", "description": "Run a command" },
    ] }]);
    answers(&stack, "engine::functions::info", info);
    let req = DescribeRequest {
        key_digest: Some(digest('a')),
        function_ids: vec![
            "shell::exec".into(),
            "approval::resolve".into(),
            "fp::pipe".into(),
            "cron::add".into(),
        ],
        namespace: None,
    };
    let described = find::describe(&stack.deps, req, &mcp()).await.unwrap();
    assert_eq!(described.functions[0]["description"], "Run a command");
    for (at, id) in [(1, "approval::resolve"), (2, "fp::pipe"), (3, "cron::add")] {
        let masked = json!({ "function_id": id, "error": "not available" });
        assert_eq!(described.functions[at], masked);
    }
    let asked = &stack.calls("engine::functions::info")[0]["function_ids"];
    assert_eq!(*asked, json!(["shell::exec"]));

    // In another namespace, whose own rules count.
    let policy = json!({ "allow": ["*"], "deny": ["laptop/web::*"] });
    set_functions(&stack, Some(policy), None).await;
    let info = json!([{ "functions": [
        { "function_id": "shell::exec", "namespace": "laptop", "description": "On the laptop" },
    ] }]);
    answers(&stack, "engine::functions::info", info);
    let req = DescribeRequest {
        key_digest: Some(digest('a')),
        function_ids: vec!["shell::exec".into(), "web::fetch".into()],
        namespace: Some("laptop".into()),
    };
    let described = find::describe(&stack.deps, req, &mcp()).await.unwrap();
    assert_eq!(described.functions[0]["description"], "On the laptop");
    assert_eq!(described.functions[1]["error"], "not available");
    let asked = stack.calls("engine::functions::info");
    let asked = asked.last().unwrap();
    assert_eq!(asked["namespace"], "laptop");
    assert_eq!(asked["function_ids"], json!(["shell::exec"]));
}
