//! Several trusted inputs on a real page, through the browser binary.
#![cfg(unix)]

use serde_json::{Value, json};

#[path = "support/held_tab.rs"]
mod held_tab;
#[path = "support/loopback.rs"]
mod loopback;
use held_tab::{Tab, person, turn};

async fn evaluate(tab: &Tab, expression: &str) -> Value {
    let result = tab
        .ask(&turn(), "evaluate", json!({ "expression": expression }))
        .await
        .unwrap();
    assert_eq!(result["ok"], true, "{result}");
    result["value"].clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_call_fills_and_sends_the_form_and_reads_the_result() {
    let tab = Tab::open("send-form").await;
    evaluate(&tab, r#"
        document.body.innerHTML = '<form><input aria-label="First"><input aria-label="Last"><input aria-label="City"><input aria-label="Code"><button>Send</button></form>';
        document.querySelector('form').onsubmit = async event => {
            event.preventDefault();
            if (!event.isTrusted) return;
            const values = [...document.querySelectorAll('input')].map(e => e.value);
            await fetch('/submit');
            document.title = 'Sent';
            document.body.innerHTML = '<button>Close</button> Thank you ' + values.join(' ');
        };
        true
    "#).await;
    let request = json!({
        "steps":[
            {"action":"type", "ref":tab.ref_of("First").await, "text":"Jean"},
            {"action":"type", "ref":tab.ref_of("Last").await, "text":"Jones"},
            {"action":"type", "ref":tab.ref_of("City").await, "text":"Paris"},
            {"action":"type", "ref":tab.ref_of("Code").await, "text":"private-4711"},
            {"action":"click", "ref":tab.ref_of("Send").await}
        ]
    });
    let result = tab.ask(&turn(), "steps", request).await.unwrap();
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["completed"].as_array().unwrap().len(), 5);
    assert_eq!(result["page"]["url"], tab.url);
    assert_eq!(result["page"]["title"], "Sent");
    assert_eq!(result["page"]["elements"][0]["label"], "Close");
    assert!(!result.to_string().contains("private-4711"));
    assert_eq!(
        evaluate(
            &tab,
            "document.body.innerText.includes('Jean Jones Paris private-4711')"
        )
        .await,
        true
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_third_failure_leaves_two_inputs_and_no_click() {
    let tab = Tab::open("third-fails").await;
    // Make the page echo the typed value into the options in the refusal.
    evaluate(&tab, "document.querySelector('input').oninput = event => document.querySelector('select').add(new Option(event.target.value)); true").await;
    let size = tab.ref_of("Size").await;
    let request = json!({
        "steps":[
            {"action":"type", "ref":tab.ref_of("Name").await, "text":"private-4711"},
            {"action":"select", "ref":size, "option":"M"},
            {"action":"select", "ref":size, "option":"XL"},
            {"action":"click", "ref":tab.ref_of("Go on").await}
        ]
    });
    let result = tab.ask(&turn(), "steps", request).await.unwrap();
    assert_eq!(result["ok"], false, "{result}");
    assert_eq!(result["failed_step"], 3);
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .contains("no enabled option")
    );
    assert_eq!(result["completed"].as_array().unwrap().len(), 2);
    assert_eq!(result["page"]["title"], "Sign in");
    assert!(!result.to_string().contains("private-4711"));
    assert_eq!(
        evaluate(&tab, "document.querySelector('select').value").await,
        "M"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_site_never_gets_the_next_step() {
    for (name, config) in [
        ("new-site", ""),
        (
            "denied-site",
            "  origin_policies:\n    localhost:\n      access: deny\n",
        ),
    ] {
        let tab = Tab::open_with(name, config, json!({})).await;
        evaluate(&tab, "document.querySelector('button').onclick = () => location.hostname = 'localhost'; true").await;
        let request = json!({"steps":[
            {"action":"click", "ref":tab.ref_of("Go on").await},
            {"action":"click", "x":50, "y":75}
        ]});
        let result = tab.ask(&turn(), "steps", request).await.unwrap();
        assert_eq!(result["failed_step"], 2, "{result}");
        assert_eq!(result["completed"].as_array().unwrap().len(), 1);
        if config.is_empty() {
            assert_eq!(result["page"]["title"], "Sign in");
            assert_eq!(evaluate(&tab, "location.hostname").await, "localhost");
            assert_eq!(evaluate(&tab, "document.title").await, "Sign in");
        } else {
            assert!(
                result["error"].as_str().unwrap().contains("denied"),
                "{result}"
            );
            assert!(result.get("page").is_none());
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn taking_the_tab_during_settling_stops_the_next_action_and_the_read() {
    let tab = Tab::open("take-between").await;
    evaluate(
        &tab,
        "document.querySelector('button').onclick = () => fetch('/slow'); true",
    )
    .await;
    let agent = turn();
    let request = json!({"steps":[
        {"action":"click", "ref":tab.ref_of("Go on").await},
        {"action":"type", "ref":tab.ref_of("Name").await, "text":"too late"}
    ]});
    let take = async {
        tab.engine
            .until("the click starts a request", || {
                tab.asked.lock().unwrap().iter().any(|s| s == "/slow")
            })
            .await;
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
    };
    let (result, ()) = tokio::join!(tab.ask(&agent, "steps", request), take);
    let result = result.unwrap();
    assert_eq!(result["failed_step"], 2, "{result}");
    assert_eq!(result["completed"].as_array().unwrap().len(), 1);
    assert!(result["error"].as_str().unwrap().contains("took control"));
    assert!(result.get("page").is_none());
    tab.hold("desk", 0).await;
    assert_eq!(
        evaluate(&tab, "document.querySelector('input').value").await,
        ""
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_action_still_works_and_a_read_only_tab_refuses_a_batch() {
    let tab = Tab::open("single-act").await;
    let scroll = json!({"action":"scroll"});
    let old = tab.ask(&turn(), "act", scroll).await.unwrap();
    assert_eq!(old, json!({"ok":true,"detail":"scrolled 600px"}));
    let typed =
        json!({"steps":[{"action":"type","ref":tab.ref_of("Name").await, "text":"private-4711"}]});
    let read = tab.ask(&turn(), "steps", typed).await.unwrap();
    assert_eq!(read["page"]["title"], "Sign in");
    assert!(!read.to_string().contains("private-4711"));
    let other = tab
        .engine
        .call(
            &person(),
            "browser::sessions::start",
            json!({
                "url":tab.url,"read_only":true
            }),
        )
        .await
        .unwrap();
    let batch = json!({"session_id":other["session_id"],"steps":[{"action":"scroll"}]});
    let error = tab.ask(&turn(), "steps", batch).await.unwrap_err();
    assert!(error.contains("read-only"), "{error}");
}
