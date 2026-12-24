//! What a call may name, and what the gate is shown of it.
use super::*;

// Prevents: a private row that can't be read giving a chat the default.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_policy_that_cannot_be_read_allows_nothing() {
    let stack = ungated().await;
    let row = (kept::SCOPE.to_string(), "s1".to_string());
    let broken = json!({ "chat": "?" });
    stack.data.lock().unwrap().state.insert(row, broken);
    chat_with_key(&stack, &digest('a')).await;
    reason(exec(&stack, "c1", 5_000).await.unwrap());
    assert_eq!(ran(&stack), 0);
}

// Prevents: a call that reaches functions neither the policy nor the gate
// sees, by itself, by a machine's name, or through an observer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn functions_that_call_others_are_refused_everywhere() {
    let stack = gated("continue").await;
    chat_with_key(&stack, &digest('a')).await;
    let steps = json!({ "steps": [{ "function": "shell::exec" }] });
    let mut calls = Vec::new();
    for id in ["fp::pipe", "fp::batch", "laptop::fp::pipe"] {
        for namespace in [None, Some("laptop".to_string())] {
            let mut req = request("", id, steps.clone());
            req.namespace = namespace;
            calls.push(req);
        }
    }
    for observe in [
        json!({ "function_id": "cron::on-tick", "target": { "function_id": "fp::pipe" } }),
        json!({
            "function_id": "cron::on-tick", "conditions": [{ "function_id": "fp::batch" }],
        }),
    ] {
        calls.push(request("", "harness::observe", observe));
    }
    for (at, mut req) in calls.into_iter().enumerate() {
        req.call_id = format!("c{at}");
        let said = format!("{} {:?} {}", req.function_id, req.namespace, req.arguments);
        let denied = reason(call(&stack.deps, req, &mcp()).await.unwrap());
        assert!(
            denied.contains("Call each function itself"),
            "{said}: {denied}"
        );
    }
    assert!(stack.calls(APPROVAL_GATE_ID).is_empty());

    // The others only compute.
    answers(&stack, "fp::when", json!([{ "stdout": "ran" }]));
    let when = request("when", "fp::when", json!({ "value": 1 }));
    assert!(is_done(&call(&stack.deps, when, &mcp()).await.unwrap()));
}

// Prevents: a person asked about something else than what runs, and a floor of
// the gate (`never`, `always_ask`) passed by naming a namespace.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_gate_is_shown_what_runs_and_where() {
    for decision in ["hold", "deny"] {
        let stack = gated(decision).await;
        let gate = json!([{ "functions": [
            { "function_id": APPROVAL_GATE_ID, "metadata": { "call_namespace": true } },
        ] }]);
        answers(&stack, "engine::functions::list", gate);
        chat_with_key(&stack, &digest('a')).await;
        for (at, namespace) in [None, Some("laptop")].into_iter().enumerate() {
            let mut req = request(&format!("c{at}"), "shell::exec", json!({ "command": "ls" }));
            req.namespace = namespace.map(str::to_string);
            req.wait_ms = Some(300);
            match call(&stack.deps, req, &mcp()).await.unwrap() {
                Answer::Waiting { .. } => assert_eq!(decision, "hold"),
                Answer::Denied { .. } => assert_eq!(decision, "deny"),
                answer => panic!("it ran: {answer:?}"),
            }
            let asked = stack.calls(APPROVAL_GATE_ID);
            assert_eq!(asked.len(), at + 1);
            let shown = &asked[at]["call"];
            assert_eq!(shown["function_id"], "shell::exec");
            assert_eq!(shown["arguments"]["command"], "ls");
            assert_eq!(shown["namespace"], namespace.unwrap_or("default"));
            assert_eq!(shown["implicit_namespace"], "default");
            assert!(!asked[at].to_string().contains("harness::tools"));
        }
        assert_eq!(ran(&stack), 0);
    }
}

// Prevents: a call that an observer makes, or a condition of it, going out
// unasked while the gate that the chat relies on is away.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_observer_calls_nothing_while_the_chats_gate_is_away() {
    for relies_on_gate in [true, false] {
        let first = match relies_on_gate {
            true => gated("continue").await,
            false => ungated().await,
        };
        chat_with_key(&first, &digest('a')).await;
        let stack = without_gate(&first).await;
        answers(&stack, "web::check", json!([{ "decision": "allow" }]));
        // A registry that is known, and has no gate.
        let functions = vec![allowed::function("shell::exec", "Run a command")];
        crate::discovery::apply(&stack.deps.functions, functions).await;
        let mut binding = allowed::observer_of_shell();
        binding.conditions = vec![crate::bindings::ConditionSpec {
            function_id: "web::check".into(),
            config: None,
        }];
        let (_, called) = crate::functions::observer_deliver::call_target(
            &stack.deps,
            &binding,
            "shell::exec",
            json!({ "command": "ls" }),
        )
        .await;
        assert_eq!(called.is_err(), relies_on_gate, "{called:?}");
        assert_eq!(ran(&stack), usize::from(!relies_on_gate));
        let checked = crate::conditions::evaluate(&stack.deps, &binding, json!({})).await;
        assert_eq!(checked.is_err(), relies_on_gate);
        let checks = stack.calls("web::check").len();
        assert_eq!(checks, usize::from(!relies_on_gate));
    }
}

// Prevents: one allow that counts for the same call made again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allow_counts_for_one_call() {
    let stack = gated("hold").await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    exec(&stack, "c1", 300).await.unwrap();
    assert!(decide(&stack, "c1", &turn, true).await);
    assert!(is_done(&ask_again(&stack, "c1").await.unwrap()));
    assert_eq!(exec(&stack, "c2", 300).await.unwrap(), waiting("c2"));
    assert_eq!(stack.calls(APPROVAL_GATE_ID).len(), 2);
    assert_eq!(ran(&stack), 1);
}

// Prevents: an answer that tells a call of another chat, or one long gone,
// from one that never was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unknown_call_is_one_answer() {
    let mut stack = ungated().await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    let never = ask_again(&stack, "c1").await.unwrap_err();
    assert_eq!(never.rejected_code().unwrap(), "tools.unknown_call");

    let row = |session_id: &str, called_at: i64| Row {
        session_id: session_id.into(),
        call_id: "c1".into(),
        turn_id: turn.clone(),
        function_id: "shell::exec".into(),
        namespace: None,
        digest: "d".into(),
        description: String::new(),
        gated: false,
        step: Step::Over { ran: true },
        called_at,
        request: "r".into(),
        mark: "m".into(),
    };
    let now = crate::types::message::AgentMessage::now_ms();
    let theirs = row("s2", now);
    assert!(store::create(&stack.deps, &theirs).await.unwrap().is_none());
    assert_eq!(ask_again(&stack, "c1").await.unwrap_err(), never);

    let eight_days = 8 * 24 * 3_600_000;
    let old = row("s1", now - eight_days);
    assert!(store::create(&stack.deps, &old).await.unwrap().is_none());
    // Not forgotten yet: it says that it ran.
    assert!(is_lost(&ask_again(&stack, "c1").await.unwrap()));
    restart(&mut stack);
    assert_eq!(ask_again(&stack, "c1").await.unwrap_err(), never);
}

// Prevents: an agent that calls on after a stop until it has ended, and
// commands it left in the background.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_closes_the_key_at_once_and_ends_background_commands() {
    let stack = ungated().await;
    let turn = chat_with_key(&stack, &digest('a')).await;
    let stopped = crate::functions::stop::handle(&stack.deps, stop_req(None)).await;
    assert!(stopped.unwrap().stopping);
    let live = stack.record("s1").await;
    assert_eq!((live.turn_id, live.status), (turn, TurnStatus::Running));
    assert_eq!(code(exec(&stack, "c1", 300).await), "chat_key.no_turn");
    assert_eq!(code(ask_again(&stack, "c1").await), "chat_key.no_turn");
    assert_eq!(ran(&stack), 0);
    let ended = stack.calls("shell::kill-session-jobs");
    assert_eq!(ended, [json!({ "session_ids": ["s1"] })]);
}
