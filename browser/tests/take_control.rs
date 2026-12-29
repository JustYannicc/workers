//! A person takes a tab from an agent and gives it back, asked of the real
//! `browser` binary with a real Chromium: a gate that one function lost shows
//! here, whatever the rules say. Fails without a Chromium.

#![cfg(unix)]

use std::time::Duration;

use browser::functions::rules::{RULES, Rule, rule};
use serde_json::{Value, json};

#[path = "support/held_tab.rs"]
mod held_tab;
#[path = "support/loopback.rs"]
mod loopback;
use held_tab::{HELD, Tab, no_persons, patient_turn, person, turn};

/// What a function needs besides the tab, for its request to be one.
fn request(function_id: &str) -> Value {
    match function_id {
        "browser::navigate" => json!({ "url": "about:blank" }),
        "browser::act" => json!({ "action": "press", "key": "Tab" }),
        "browser::steps" => json!({ "steps": [{ "action": "scroll" }] }),
        "browser::run" => json!({ "goal": "signed in" }),
        "browser::evaluate" => json!({ "expression": "1" }),
        "browser::execute" => json!({ "code": "return 1" }),
        "browser::handoff" => json!({ "instructions": "Sign in" }),
        "browser::history" => json!({ "action": "reload" }),
        "browser::styles::read" => json!({ "ref": "n1" }),
        "browser::styles::write" => json!({ "ref": "n1", "property": "color", "value": "red" }),
        "browser::stream::start" | "browser::stream::renew" | "browser::stream::stop" => {
            json!({ "viewer_id": "agent" })
        }
        "browser::stream::answer" => json!({ "viewer_id": "agent", "sdp": "" }),
        "browser::recording::start" => json!({ "path": "/nowhere/agent.webm" }),
        "browser::pick::hint" | "browser::pick::resolve" => json!({ "x": 1, "y": 1 }),
        "browser::find-in-page" => json!({ "query": "Go" }),
        "browser::download" | "browser::download::remove" => json!({ "guid": "none" }),
        "browser::upload" => json!({ "selector": "input", "files": [] }),
        "browser::resize" => json!({ "width": 800, "height": 600 }),
        "browser::cookies::set" => json!({ "cookies": [] }),
        _ => json!({}),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn while_a_person_has_a_tab_nobody_else_acts_in_it_or_reads_it() {
    let tab = Tab::open("others").await;
    // A function somebody adds says what it does with a tab a person has.
    let registered = tab.engine.registered.lock().unwrap().clone();
    for id in &registered {
        let known = id.starts_with("browser::on-")
            || ["browser::ui-content", "browser::native-ui"].contains(&id.as_str())
            || rule(id).is_some();
        assert!(known, "{id} has no rule");
    }

    // Only a person takes a tab.
    for agent in no_persons() {
        let asked = json!({ "holder": "agent", "seconds": 30 });
        let refused = tab.ask(&agent, "sessions::hold", asked).await.unwrap_err();
        assert!(refused.contains("is for a person"), "{agent}: {refused}");
    }
    assert_eq!(tab.hold("desk", 60).await["yours"], true);

    let gated = RULES.iter().filter(|(_, rule)| *rule != Rule::Open);
    for (id, rule) in gated {
        let function = id.strip_prefix("browser::").unwrap();
        for agent in no_persons() {
            // Not even with the person's word.
            let mut asked = request(id);
            asked["holder"] = json!("desk");
            let refused = tab.ask(&agent, function, asked).await;
            assert!(
                refused.as_ref().is_err_and(|why| why.contains(HELD)),
                "{id} for {agent}: {refused:?}"
            );
        }
        // Somebody else looks on, and does no more than that.
        if *rule != Rule::Watch {
            let refused = tab.ask(&person(), function, request(id)).await;
            assert!(
                refused.as_ref().is_err_and(|why| why.contains(HELD)),
                "{id} for somebody else: {refused:?}"
            );
        }
    }
    let cleared = tab
        .engine
        .call(&turn(), "browser::clear-browser-data", json!({}))
        .await;
    assert!(cleared.unwrap_err().contains(HELD));

    // Nor does somebody else take it away, renew it or give it back.
    assert_eq!(tab.hold("phone", 60).await["yours"], false);
    assert_eq!(tab.hold("phone", 0).await["yours"], false);
    assert_eq!(tab.listed(&person(), "desk").await["hold"]["yours"], true);

    // Where the person is stays theirs, and the word is never told.
    for agent in no_persons() {
        let told = tab.listed(&agent, "desk").await;
        assert_eq!(told["hold"]["yours"], false, "{agent}: {told}");
        assert_eq!(told["url"], "", "{agent}: {told}");
        assert!(told.get("title").is_none(), "{agent}: {told}");
        assert!(!told.to_string().contains("desk"), "{agent}: {told}");
    }

    // The one who has it does what they want.
    let typed = json!({ "action": "click", "x": 50, "y": 75, "holder": "desk" });
    tab.ask(&person(), "act", typed).await.expect("theirs");
    let shot = json!({ "holder": "desk" });
    tab.ask(&person(), "screenshot", shot)
        .await
        .expect("theirs");
    assert_eq!(tab.listed(&person(), "desk").await["title"], "Pressed");

    assert!(tab.hold("desk", 0).await.is_null(), "given back");
    tab.ask(&turn(), "screenshot", json!({}))
        .await
        .expect("anybody's");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn giving_a_tab_back_answers_the_agent_and_voids_what_it_read_before() {
    let tab = Tab::open("back").await;
    let button = tab.ref_of("Go on").await;
    let asked = json!({ "instructions": "Sign in" });
    let turn_of = patient_turn();
    let handoff = tab.ask(&turn_of, "handoff", asked);
    let person_does = async {
        let waiting = loop {
            let listed = tab.listed(&person(), "desk").await;
            if let Some(waiting) = listed["handoffs"].get(0) {
                break waiting.clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let has = waiting["until_ms"].as_i64().unwrap() - waiting["timestamp"].as_i64().unwrap();
        assert!((599_000..=600_000).contains(&has), "ten minutes: {has}");
        let most = waiting["last_ms"].as_i64().unwrap() - waiting["timestamp"].as_i64().unwrap();
        assert!(
            (869_000..=870_000).contains(&most),
            "less than its caller: {most}"
        );
        let more = json!({ "handoff_id": waiting["handoff_id"] });
        let extended = tab.ask(&person(), "handoff::extend", more.clone()).await;
        let until_ms = extended.expect("more time")["until_ms"].as_i64();
        assert!(until_ms > waiting["until_ms"].as_i64(), "{until_ms:?}");
        assert!(tab.ask(&turn(), "handoff::extend", more).await.is_err());

        assert_eq!(tab.hold("desk", 60).await["yours"], true);
        assert!(tab.hold("desk", 0).await.is_null());
    };
    let (answer, ()) = tokio::join!(handoff, person_does);
    let answer = answer.expect("the handoff ends");
    assert_eq!(answer["confirmed"], true, "{answer}");
    assert_eq!(answer["via"], "given_back", "{answer}");

    let press = |r: &str| json!({ "action": "click", "ref": r });
    let old = tab.ask(&turn(), "act", press(&button)).await.unwrap_err();
    assert!(old.contains("unknown ref"), "{old}");
    let fresh = tab.ref_of("Go on").await;
    assert_ne!(fresh, button);
    tab.ask(&turn(), "act", press(&fresh))
        .await
        .expect("read anew");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_first_click_takes_the_tab_unless_an_agent_is_in_the_middle_of_a_step() {
    let tab = Tab::open("click").await;
    let click = || json!({ "action": "click", "x": 50, "y": 75, "holder": "desk" });

    // Without a word nobody takes anything, as an older page does.
    let plain = json!({ "action": "click", "x": 50, "y": 25 });
    tab.ask(&person(), "act", plain).await.expect("as before");
    assert!(tab.listed(&person(), "desk").await["hold"].is_null());

    // The judge never answers, so the run is one long step.
    let turn_of = turn();
    let run = tab.ask(&turn_of, "run", json!({ "goal": "signed in" }));
    let person_does = async {
        let judged = || {
            tab.engine
                .asked
                .lock()
                .unwrap()
                .iter()
                .any(|id| id == "judge::evaluate")
        };
        tab.engine.until("the run asks the judge", judged).await;
        let refused = tab.ask(&person(), "act", click()).await.unwrap_err();
        assert!(refused.contains("in the middle of a step"), "{refused}");
        let listed = tab.listed(&person(), "desk").await;
        assert_eq!(listed["agent_working"], true, "{listed}");
        assert!(listed["hold"].is_null(), "{listed}");
        // Asked outright, it is theirs, and the run ends there.
        let begun = tokio::time::Instant::now();
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
        assert!(
            begun.elapsed() < Duration::from_secs(4),
            "it waited for the judge"
        );
    };
    let (ended, ()) = tokio::join!(run, person_does);
    let ended = ended.expect("the run says how far it got");
    assert_eq!(ended["status"], "person_took_control", "{ended}");
    assert_eq!(ended["steps"], json!([]), "{ended}");
    assert!(tab.hold("desk", 0).await.is_null());

    tab.ask(&person(), "act", click())
        .await
        .expect("nobody works here");
    assert_eq!(tab.listed(&person(), "desk").await["hold"]["yours"], true);
    let refused = tab.ask(&turn(), "screenshot", json!({})).await;
    assert!(refused.unwrap_err().contains(HELD));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_script_that_does_not_end_is_named_and_its_answer_withheld() {
    let tab = Tab::open("script").await;
    let turn_of = turn();
    let script = "state.seen = 'secret'; await sleep(8000); return 'secret'";
    let script = json!({ "code": script, "timeout_ms": 20_000 });
    let script = tab.ask(&turn_of, "execute", script);
    let person_does = async {
        while tab.listed(&person(), "desk").await["agent_working"] != true {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let asked = json!({ "holder": "desk", "seconds": 60 });
        tab.ask(&person(), "sessions::hold", asked).await.unwrap()
    };
    let (answer, taken) = tokio::join!(script, person_does);
    assert_eq!(taken["hold"]["yours"], true, "{taken}");
    assert_eq!(taken["still_running"], "browser::execute", "{taken}");
    let withheld = answer.unwrap_err();
    assert!(withheld.contains("took control"), "{withheld}");
    assert!(!withheld.contains("secret"), "{withheld}");
    // Nor does the next script get what this one kept.
    tab.hold("desk", 0).await;
    let next = tab.ask(&turn_of, "execute", json!({ "code": "return state" }));
    let next = next.await.expect("anybody's");
    assert_eq!(next["ok"], true, "{next}");
    assert!(!next.to_string().contains("secret"), "{next}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_that_waited_its_turn_does_nothing_once_the_tab_was_taken() {
    let tab = Tab::open("queued").await;
    let turn_of = turn();
    let load = json!({ "url": format!("{}slow", tab.url) });
    let load = tab.ask(&turn_of, "navigate", load);
    let script = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let script = json!({ "code": "document.title = 'Theirs'" });
        tab.ask(&turn_of, "execute", script).await
    };
    let person_does = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
    };
    let (load, script, ()) = tokio::join!(load, script, person_does);
    assert!(load.unwrap_err().contains("took control"));
    assert!(script.unwrap_err().contains("took control"));
    let title = tab.listed(&person(), "desk").await["title"].clone();
    assert_eq!(title, "Sign in", "the script ran under their hands");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_persons_own_load_goes_on_when_they_click_meanwhile() {
    let tab = Tab::open("own").await;
    let person_of = person();
    let load = json!({ "url": format!("{}slow", tab.url), "holder": "desk" });
    let load = tab.ask(&person_of, "navigate", load);
    let clicks = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let click = json!({ "action": "click", "x": 50, "y": 25, "holder": "desk" });
        tab.ask(&person(), "act", click).await.expect("theirs");
        assert_eq!(tab.listed(&person(), "desk").await["hold"]["yours"], true);
    };
    let (load, ()) = tokio::join!(load, clicks);
    assert_eq!(load.expect("their own page")["ok"], true);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_tab_whose_time_is_over_stays_as_long_as_a_person_has_it() {
    let tab = Tab::open_with("time", "", json!({ "ttl_ms": 6_000 })).await;
    assert_eq!(tab.hold("desk", 60).await["yours"], true);
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(tab.listed(&person(), "desk").await["hold"]["yours"], true);
    tab.hold("desk", 0).await;
    for _ in 0..50 {
        if tab.listed(&person(), "desk").await.is_null() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("it never closed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_script_that_outlived_its_call_is_still_named() {
    let tab = Tab::open("outlived").await;
    let script = json!({ "code": "await sleep(12000)", "timeout_ms": 1_000 });
    let timed_out = tab
        .ask(&turn(), "execute", script)
        .await
        .expect("an answer");
    assert_eq!(timed_out["ok"], false, "{timed_out}");
    let asked = json!({ "holder": "desk", "seconds": 60 });
    let taken = tab.ask(&person(), "sessions::hold", asked).await.unwrap();
    assert_eq!(taken["still_running"], "browser::execute", "{taken}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_video_follows_control_again_and_again_and_leaves_an_agent_out() {
    let tab = Tab::open_with("video", "  live_view: webrtc\n", json!({})).await;
    let agents = json!({ "viewer_id": "agent", "lease_ms": 120_000 });
    tab.ask(&turn(), "stream::start", agents)
        .await
        .expect("a stream");
    let mine = json!({ "viewer_id": "desk", "holder": "desk", "lease_ms": 120_000 });
    tab.ask(&person(), "stream::start", mine)
        .await
        .expect("a stream");

    assert_eq!(tab.hold("desk", 60).await["yours"], true);
    // Asked by somebody who may: the agent's own renewal is refused anyway.
    let alive = async |viewer: &str| {
        let renewal = json!({ "viewer_id": viewer });
        let answer = tab.ask(&person(), "stream::renew", renewal).await;
        answer.expect("an answer")["alive"].clone()
    };
    assert_eq!(alive("agent").await, false);
    assert_eq!(alive("desk").await, true);

    // Every renewal says it again, for an extension that missed it.
    let follows = || tab.log_lines("the live view follows who has control");
    let before = follows();
    let renewal = json!({ "holder": "desk", "seconds": 60, "renew": true });
    tab.ask(&person(), "sessions::hold", renewal).await.unwrap();
    assert!(follows() > before, "a renewed hold");
    let before = follows();
    tab.hold("desk", 60).await;
    assert!(follows() > before, "a hold taken again");
    tab.hold("desk", 0).await;
    let before = follows();
    alive("desk").await;
    assert!(follows() > before, "a viewer's renewal");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_act_a_busy_page_held_up_does_not_land_after_the_take() {
    let tab = Tab::open("busy").await;
    let (button, field, size) = (
        tab.ref_of("Go on").await,
        tab.ref_of("Name").await,
        tab.ref_of("Size").await,
    );
    let agent = turn();
    // Answers nothing for longer than a step under way is waited for.
    let busy =
        "setTimeout(() => { const from = Date.now(); while (Date.now() - from < 9000); }, 500)";
    let busy = json!({ "expression": busy });
    tab.ask(&agent, "evaluate", busy)
        .await
        .expect("it starts later");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let act = |act: Value| tab.ask(&agent, "act", act);
    let acts = futures::future::join_all([
        act(json!({ "action": "click", "ref": button })),
        act(json!({ "action": "type", "ref": field, "text": "theirs" })),
        act(json!({ "action": "select", "ref": size, "option": "M" })),
        act(json!({ "action": "click", "x": 50, "y": 75 })),
    ]);
    let person_does = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
    };
    let (acts, ()) = tokio::join!(acts, person_does);
    for act in acts {
        let why = act.unwrap_err();
        // "done", or "clicked or typed" once the mouse has moved.
        assert!(why.contains("nothing was"), "{why}");
    }
    tab.hold("desk", 0).await;
    let shows = "[document.title, ...[...document.querySelectorAll('input, select')]\
         .map((field) => field.value)].join('|')";
    let shows = json!({ "expression": shows });
    let shows = tab.ask(&agent, "evaluate", shows).await.expect("anybody's");
    assert_eq!(shows["value"], "Sign in||S", "{shows}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_act_that_wakes_a_tab_does_nothing_once_the_tab_was_taken() {
    let tab = Tab::open_with("waking", "  inactive_after_ms: 2000\n", json!({})).await;
    let slow_to_wake = json!({ "url": format!("{}later", tab.url) });
    tab.ask(&person(), "navigate", slow_to_wake)
        .await
        .expect("quick this once");
    let asleep = async {
        while tab.listed(&person(), "desk").await["active"] != false {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let slept = tokio::time::timeout(Duration::from_secs(20), asleep).await;
    slept.expect("it goes to sleep");
    let agent = turn();
    let click = tab.ask(
        &agent,
        "act",
        json!({ "action": "click", "x": 50, "y": 75 }),
    );
    let person_does = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
    };
    let (click, ()) = tokio::join!(click, person_does);
    let why = click.unwrap_err();
    assert!(why.contains("nothing was done"), "{why}");
    // The page came up for whoever has the tab.
    let page = tab.listed(&person(), "desk").await;
    assert_eq!(page["title"], "Sign in", "{page}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_second_click_of_two_does_not_land_after_the_take() {
    let tab = Tab::open("double").await;
    let agent = turn();
    // The page is busy with the first click for longer than a step is waited for.
    let counts = "window.clicks = 0; document.querySelector('button').addEventListener('click', () => {\
         window.clicks += 1; const from = Date.now(); while (Date.now() - from < 8000); })";
    let counts = json!({ "expression": counts });
    tab.ask(&agent, "evaluate", counts)
        .await
        .expect("it listens");
    let twice = json!({ "action": "click", "x": 50, "y": 75, "click_count": 2 });
    let twice = tab.ask(&agent, "act", twice);
    let person_does = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(tab.hold("desk", 60).await["yours"], true);
    };
    let (twice, ()) = tokio::join!(twice, person_does);
    let why = twice.unwrap_err();
    assert!(
        why.contains("before this step ended"),
        "one did land: {why}"
    );
    tab.hold("desk", 0).await;
    let clicks = json!({ "expression": "window.clicks" });
    let clicks = tab
        .ask(&agent, "evaluate", clicks)
        .await
        .expect("anybody's");
    assert_eq!(clicks["value"], 1, "{clicks}");
}
