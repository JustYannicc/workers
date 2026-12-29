//! What an agent is told of a tab a person has or had, and what it can answer
//! for them, asked of the real `browser` binary with a real Chromium. Fails
//! without a Chromium.

#![cfg(unix)]

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

#[path = "support/held_tab.rs"]
mod held_tab;
#[path = "support/loopback.rs"]
mod loopback;
use held_tab::{Tab, no_persons, patient_turn, person, turn};

/// What a person types goes into the page, and the word they hold the tab with to
/// this worker. Neither is in its telemetry or its log, whether a call goes well or not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_person_types_is_on_no_span_and_in_no_log() {
    const TYPED: &str = "correct-horse-4711";
    const HOLDER: &str = "desk-battery-staple";
    let tab = Tab::open("spans").await;
    let person = person();
    tab.hold(HOLDER, 60).await;
    let field = json!({ "action": "click", "x": 50, "y": 25, "holder": HOLDER });
    tab.ask(&person, "act", field).await.expect("theirs");
    let typed = json!({ "action": "type", "text": TYPED, "holder": HOLDER });
    tab.ask(&person, "act", typed).await.expect("theirs");
    // Refused: errors are on a span whatever they say.
    let key = json!({ "action": "press", "key": "\u{df}", "holder": HOLDER });
    let refused = tab.ask(&person, "act", key).await.unwrap_err();
    assert!(!refused.contains('\u{df}'), "{refused}");
    let gone = json!({ "action": "type", "ref": "e99", "text": TYPED, "holder": HOLDER });
    let refused = tab.ask(&person, "act", gone).await.unwrap_err();
    assert!(!refused.contains(TYPED), "{refused}");
    tab.hold(HOLDER, 0).await;
    let value = json!({ "expression": "document.querySelector('input').value" });
    let value = tab.ask(&person, "evaluate", value).await;
    assert_eq!(value.expect("nobody holds it")["value"], TYPED);

    let steps = json!({"steps": [
        {"action": "type", "ref": tab.ref_of("Name").await, "text": TYPED},
        {"action": "click", "ref": "e99"}
    ]});
    let failed = tab.ask(&turn(), "steps", steps).await.unwrap();
    assert_eq!(failed["failed_step"], 2);
    assert!(!failed.to_string().contains(TYPED));

    let holds = |bytes: &[u8], word: &str| bytes.windows(word.len()).any(|w| w == word.as_bytes());
    let sent = || tab.engine.telemetry.lock().unwrap().clone();
    // The last call's span is there, so the ones before it are too.
    tab.ask(&person, "doctor", json!({}))
        .await
        .expect("anybody's");
    tab.engine
        .until("the spans arrive", || {
            holds(&sent(), "execute browser::doctor")
        })
        .await;
    assert!(
        holds(&sent(), "execute browser::act"),
        "nothing was checked"
    );
    let log = std::fs::read(tab.folder.join("worker.log")).unwrap();
    for word in [TYPED, HOLDER] {
        assert!(!holds(&sent(), word), "{word} is on a span");
        assert!(!holds(&log, word), "{word} is in the log");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_recorded_while_a_person_had_the_tab_stays_theirs() {
    let tab = Tab::open("recorded").await;
    let person = person();
    tab.hold("desk", 60).await;
    let click = json!({ "action": "click", "x": 50, "y": 75, "holder": "desk" });
    tab.ask(&person, "act", click).await.expect("theirs");
    let account = json!({ "url": format!("{}account?id=4711", tab.url), "holder": "desk" });
    tab.ask(&person, "navigate", account).await.expect("theirs");
    let after = json!({ "url": format!("{}after", tab.url), "holder": "desk" });
    tab.ask(&person, "navigate", after).await.expect("theirs");
    tokio::time::sleep(Duration::from_secs(1)).await;
    tab.hold("desk", 0).await;
    for log in ["console::read", "network::read", "history::list"] {
        let whole = tab.ask(&person, log, json!({})).await.expect("anybody's");
        assert!(whole.to_string().contains("4711"), "{log}: {whole}");
        for agent in no_persons() {
            let told = tab.ask(&agent, log, json!({})).await.expect("anybody's");
            assert!(!told.to_string().contains("4711"), "{log}, {agent}: {told}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_a_person_downloaded_stays_theirs() {
    let tab = Tab::open("downloaded").await;
    let (person, agent) = (person(), turn());
    tab.hold("desk", 60).await;
    let file = json!({ "url": format!("{}file", tab.url), "holder": "desk" });
    let began = tab.ask(&person, "navigate", file).await.expect("theirs");
    let guid = began["download"]["guid"].clone();
    assert!(guid.is_string(), "{began}");
    let there = async {
        loop {
            let holder = json!({ "holder": "desk" });
            let list = tab.ask(&person, "downloads::list", holder).await.unwrap();
            if list["downloads"][0]["state"] == "completed" {
                break list;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let there = tokio::time::timeout(Duration::from_secs(20), there).await;
    let there = there.expect("it is saved");
    assert_eq!(there["downloads"][0]["while_held"], true, "{there}");
    tab.hold("desk", 0).await;

    let told = tab.ask(&agent, "downloads::list", json!({})).await.unwrap();
    assert_eq!(told["downloads"], json!([]), "{told}");
    let which = json!({ "guid": guid });
    assert!(tab.ask(&agent, "download", which.clone()).await.is_err());
    let read = tab.ask(&person, "download", which).await.expect("theirs");
    assert_eq!(read["file_name"], "statement.pdf", "{read}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_an_agent_asked_of_a_person_goes_with_its_turn() {
    let tab = Tab::open("turn").await;
    let turn_of = patient_turn();
    let asks = tab.ask(&turn_of, "handoff", json!({ "instructions": "Sign in" }));
    let ends = async {
        while tab.listed(&person(), "desk").await["handoffs"][0].is_null() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let ended = async |session: &str| {
            // As the engine calls the target of an observer.
            let envelope = json!({
                "observer_id": "obs-1",
                "activation_id": "act-1",
                "function_id": "harness::on-turn-completed",
                "invocation_id": "inv-1",
                "status": "success",
                "started_at_ms": 1,
                "duration_ms": 0.5,
                "output": { "session_id": session, "turn_id": "t", "status": "cancelled" },
            });
            tab.engine
                .call(&person(), "browser::on-turn-ended", envelope)
                .await
                .expect("heard")
        };
        ended("s-other").await;
        assert!(tab.listed(&person(), "desk").await["handoffs"][0].is_object());
        ended("s-agent").await;
    };
    let (answer, ()) = tokio::join!(asks, ends);
    assert_eq!(answer.expect("it ends")["via"], "cancelled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_agent_answers_what_a_person_is_asked() {
    let tab = Tab::open("answers").await;
    // Nobody has the tab: the question alone keeps them out.
    let asker = patient_turn();
    let asks = tab.ask(&asker, "handoff", json!({ "instructions": "Sign in" }));
    let answers = async {
        let question = async || tab.listed(&person(), "desk").await["handoffs"][0].clone();
        let asked = loop {
            let asked = question().await;
            if asked.is_object() {
                break asked;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let confirm = "browser::handoff::confirm";
        let by_id = json!({ "handoff_id": asked["handoff_id"] });
        let session_id = tab.listed(&person(), "desk").await["session_id"].clone();
        let by_session = json!({ "session_id": session_id });
        let another = json!({ "baggage": "iii.session.id=s-another" });
        for agent in no_persons().into_iter().chain([another]) {
            let more = "browser::handoff::extend";
            for (function, which) in [(confirm, &by_id), (confirm, &by_session), (more, &by_id)] {
                let refused = tab.engine.call(&agent, function, which.clone()).await;
                let why = refused.expect_err("an agent answered");
                assert!(why.contains("is for a person"), "{agent}: {why}");
                assert_eq!(question().await["handoff_id"], asked["handoff_id"]);
            }
        }
        // An answer ends no control of the tab.
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
        let answered = tab.engine.call(&person(), confirm, by_id).await;
        assert_eq!(answered.expect("the page's button")["ok"], true);
        assert_eq!(tab.listed(&person(), "desk").await["hold"]["yours"], true);
    };
    let (answer, ()) = tokio::join!(asks, answers);
    let answer = answer.expect("it ends");
    assert_eq!(answer["via"], "confirm_call", "{answer}");
    assert_eq!(answer["url"], "", "where they are stays theirs: {answer}");
}

/// A browser of somebody's own, reachable over CDP.
struct OwnBrowser(Child);

impl Drop for OwnBrowser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_tab_of_an_attached_browser_is_neither_told_nor_adopted() {
    let tab = Tab::open_with("attached", "  allow_attach: true\n", json!({})).await;
    let profile = tab.folder.join("own-browser");
    let config = browser::config::WorkerConfig::default();
    let chromium = browser::chromium::resolve_executable(&config).expect("a Chromium");
    let _own = OwnBrowser(
        Command::new(chromium.path)
            .args(["--headless=new", "--no-first-run"])
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start it"),
    );
    let port = profile.join("DevToolsActivePort");
    tab.engine.until("it listens", || port.exists()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let port = std::fs::read_to_string(port).unwrap();
    let cdp_url = format!("http://127.0.0.1:{}", port.lines().next().unwrap());

    let account = format!("{}account?id=4711", tab.url);
    let attach = json!({ "cdp_url": cdp_url, "url": account });
    let attached = tab
        .engine
        .call(&person(), "browser::sessions::attach", attach)
        .await
        .expect("a page in it");
    let adopt = json!({ "cdp_url": cdp_url, "adopt_url_substring": "account" });
    let adopt = async || {
        let asked = adopt.clone();
        tab.engine
            .call(&turn(), "browser::sessions::attach", asked)
            .await
    };
    // One session per page, before anybody has it too.
    let why = adopt().await.unwrap_err();
    assert!(why.contains("already used by another session"), "{why}");
    let hold = json!({ "session_id": attached["session_id"], "holder": "desk", "seconds": 60 });
    let held = tab
        .engine
        .call(&person(), "browser::sessions::hold", hold)
        .await;
    assert_eq!(held.unwrap()["hold"]["yours"], true);

    let list = async |who: Value| {
        let asked = json!({ "cdp_url": cdp_url });
        let listed = tab.engine.call(&who, "browser::tabs::list", asked).await;
        listed.expect("a list").to_string()
    };
    assert!(list(person()).await.contains("4711"));
    let told = list(turn()).await;
    assert!(
        !told.contains("4711") && !told.contains("Sign in"),
        "{told}"
    );
    let why = adopt().await.unwrap_err();
    assert!(why.contains("already used by another session"), "{why}");
    assert!(!why.contains("4711"), "{why}");
}
