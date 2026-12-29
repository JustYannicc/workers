//! Taking control of a tab that is still being opened, waking up or going away,
//! through the real `browser` binary and a loopback engine.
#![cfg(unix)]

use std::time::Duration;

use serde_json::{Value, json};

#[path = "support/held_tab.rs"]
mod held_tab;
#[path = "support/loopback.rs"]
mod loopback;
use held_tab::{Tab, no_persons, person, turn};

const START: &str = "browser::sessions::start";

/// Take the tab `id`, whatever still runs in it.
async fn take(tab: &Tab, id: &Value) {
    let asked = json!({ "session_id": id, "holder": "desk", "seconds": 60 });
    let held = tab
        .engine
        .call(&person(), "browser::sessions::hold", asked)
        .await;
    assert_eq!(held.expect("a person may")["hold"]["yours"], true);
}

/// Close the tab `id` that was taken like that.
async fn close(tab: &Tab, id: &Value) {
    let theirs = json!({ "session_id": id, "holder": "desk" });
    let closed = tab
        .engine
        .call(&person(), "browser::sessions::stop", theirs)
        .await;
    closed.expect("theirs to close");
}

/// The answer of an opening that a person overtook in the tab `id`.
fn goes_no_further(started: &Value, id: &Value) {
    assert_eq!(started["session_id"], *id, "{started}");
    assert_eq!(started["url"], "", "{started}");
    let why = started["error"].as_str().expect("why");
    assert!(why.contains("took control"), "{started}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_opening_does_not_tell_where_the_person_went_who_took_the_tab() {
    let tab = Tab::open("opening").await;
    let relay = no_persons()[2].clone();
    for who in [turn(), relay, person()] {
        let url = format!("{}waits", tab.url);
        let started = tab.engine.call(&who, START, json!({ "url": url }));
        let person_does = async {
            let id = tab.second(|tab| tab["title"] == "Waits").await["session_id"].clone();
            let click = async {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let link = json!({
                    "session_id": id, "action": "click", "x": 50, "y": 25, "holder": "desk"
                });
                tab.engine.call(&person(), "browser::act", link).await
            };
            let (clicked, ()) = tokio::join!(click, take(&tab, &id));
            clicked.expect("theirs");
            id
        };
        let (started, id) = tokio::join!(started, person_does);
        let started = started.expect("it is open");
        let went = |tab: &Value| tab["url"].as_str().unwrap().contains("4711");
        tab.second(went).await;
        if who == person() {
            assert!(went(&started), "their own start: {started}");
        } else {
            goes_no_further(&started, &id);
        }
        close(&tab, &id).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_opening_that_fails_leaves_the_tab_to_the_person_who_took_it() {
    let elsewhere = "  origin_policies:\n    localhost:\n      access: deny\n";
    let tab = Tab::open_with("refused", elsewhere, json!({})).await;
    let plain_tls = tab.url.replace("http://", "https://");
    // One is refused on its way, the other would be tried again without TLS.
    for url in [format!("{}moves", tab.url), format!("{plain_tls}plain")] {
        let agent = turn();
        let started = tab.engine.call(&agent, START, json!({ "url": url }));
        let person_does = async {
            let id = tab.second(|tab| tab["active"] == true).await["session_id"].clone();
            take(&tab, &id).await;
            id
        };
        let (started, id) = tokio::join!(started, person_does);
        goes_no_further(&started.expect("it is open"), &id);
        let still = tab.second(|_| true).await;
        assert_eq!(still["session_id"], id, "{url}");
        assert!(still["hold"].is_object(), "{url}: {still}");
        let asked = tab.asked.lock().unwrap().clone();
        assert!(!asked.iter().any(|path| path == "/plain"), "{asked:?}");
        close(&tab, &id).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_tab_that_two_calls_wake_loads_its_page_once() {
    let tab = Tab::open_with("reopened", "  inactive_after_ms: 2000\n", json!({})).await;
    let account = json!({ "url": format!("{}account", tab.url) });
    tab.ask(&person(), "navigate", account)
        .await
        .expect("quick");
    let asleep = async {
        while tab.listed(&person(), "desk").await["active"] != false {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let slept = tokio::time::timeout(Duration::from_secs(20), asleep).await;
    slept.expect("it goes to sleep");
    let title = || json!({ "expression": "document.title" });
    let (agent, somebody) = (turn(), person());
    let (one, two) = tokio::join!(
        tab.ask(&agent, "evaluate", title()),
        tab.ask(&somebody, "evaluate", title())
    );
    let asked = tab.asked.lock().unwrap().clone();
    let loads = asked.iter().filter(|path| *path == "/account").count();
    assert_eq!(
        loads, 2,
        "once when it was awake, once to wake it: {asked:?}"
    );
    for title in [one, two] {
        assert_eq!(title.expect("awake")["value"], "Sign in");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_tab_its_person_closes_while_it_is_listed_is_not_in_the_list() {
    let tab = Tab::open("closed").await;
    let account = json!({ "url": format!("{}account?id=4711", tab.url) });
    tab.ask(&person(), "navigate", account)
        .await
        .expect("quick");
    // A list waits two seconds for the title of a page that doesn't answer.
    let busy =
        "setTimeout(() => { const from = Date.now(); while (Date.now() - from < 8000); }, 2000)";
    let busy = json!({ "expression": busy });
    tab.ask(&person(), "evaluate", busy).await.expect("later");
    tab.hold("desk", 60).await;
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let relay = no_persons()[2].clone();
    let listed = tab
        .engine
        .call(&relay, "browser::sessions::list", json!({}));
    let closes = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let theirs = json!({ "holder": "desk" });
        tab.ask(&person(), "sessions::stop", theirs).await
    };
    let (listed, closed) = tokio::join!(listed, closes);
    closed.expect("theirs to close");
    assert_eq!(listed.expect("a list")["sessions"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_last_picture_of_a_tab_a_person_had_stays_theirs() {
    let tab = Tab::open("picture").await;
    let watch = json!({ "viewer_id": "desk" });
    tab.ask(&person(), "screencast::start", watch)
        .await
        .expect("a picture");
    tab.hold("desk", 60).await;
    let click = json!({ "action": "click", "x": 50, "y": 75, "holder": "desk" });
    tab.ask(&person(), "act", click).await.expect("theirs");
    // What the click drew is there, and the page draws nothing after it.
    tokio::time::sleep(Duration::from_secs(2)).await;
    tab.hold("desk", 0).await;
    let relay = no_persons()[2].clone();
    let told = tab
        .ask(&relay, "frame", json!({}))
        .await
        .expect("anybody's");
    assert!(told["frame"].is_null(), "of the time they had it");
    let theirs = tab.ask(&person(), "frame", json!({})).await;
    assert!(theirs.expect("theirs")["frame"].is_string());
}
