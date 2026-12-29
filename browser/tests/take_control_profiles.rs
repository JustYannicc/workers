//! Taking control of a tab, with profiles: of a tab a person has, whoever is no
//! person gets nothing and only the person's own screens hear, in a profile that
//! is open to agents and in one that is closed to them. Over a real engine:
//! returns early without an `iii`, as the other engine tests do
//! (`support/required.rs`); without a Chromium it fails.
#![cfg(unix)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use browser::events::{self, Emitter, EventKind, FrameEventPayload};
use browser::functions;
use iii_sdk::{Capture, IIIClient, RegisterFunction, Source};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

#[path = "support/private_home.rs"]
mod private_home;
#[path = "support/profile_engine.rs"]
mod profile_engine;
#[path = "support/profile_world.rs"]
mod profile_world;
#[path = "support/required.rs"]
mod required;

use profile_engine::{World, ask};
use profile_world::serve_site;

/// The console's page and the iii app.
const SCREENS: [&str; 2] = [
    "iii::browser-ui::seen::r1::console-3f0e8a52-7c1b-4e0e-9a53-0c5b8f3f7a11",
    "iii::browser-ui::on-navigated::android-3::console-android-4f2a9c1e7b30-0a1b2c3d",
];
/// A target of somebody's own, and where agents hear.
const OTHERS: [&str; 2] = ["observertest::seen", "harness::observer::deliver"];
const HEARD: [&str; 5] = [
    events::ON_NAVIGATED_FN,
    events::ON_FRAME_EVENT_FN,
    functions::NAVIGATE_ID,
    functions::ACT_ID,
    functions::SESSIONS_LIST_ID,
];

type Told = Arc<Mutex<Vec<(&'static str, Value)>>>;

async fn person(client: &IIIClient, function: &str, payload: Value) -> Result<Value, String> {
    ask(client, false, function, payload).await
}

/// Register every target and let it observe all of `HEARD`.
async fn listen(somebody: &IIIClient, told: &Told) {
    for target in SCREENS.into_iter().chain(OTHERS) {
        let heard = told.clone();
        somebody.register_function(
            target,
            RegisterFunction::new(move |observed: Value| {
                heard.lock().unwrap().push((target, observed));
                Ok::<_, iii_sdk::errors::Error>(json!({ "ok": true }))
            }),
        );
        for function in HEARD {
            // Of the calls that are refused, too.
            let whole = [Capture::Input, Capture::Output, Capture::Error];
            let source = Source::function(function).capture(whole);
            let observer = somebody.observe(source, target);
            timeout(Duration::from_secs(30), observer.ready())
                .await
                .expect("the observer in time")
                .unwrap_or_else(|error| panic!("{target}: {error}"));
            // It stays: the client goes with the test.
            std::mem::forget(observer);
        }
    }
}

/// Go to `url` in the tab, scroll, list the tabs, and show a frame.
async fn use_tab(world: &World, by: &IIIClient, tab: &str, url: &str, holder: Option<&str>) {
    let said = |mut payload: Value| {
        if let Some(holder) = holder {
            payload["holder"] = json!(holder);
        }
        payload
    };
    let go = said(json!({ "session_id": tab, "url": url }));
    person(by, functions::NAVIGATE_ID, go)
        .await
        .expect("it goes there");
    let scroll = said(json!({ "session_id": tab, "action": "scroll", "delta_y": 1 }));
    person(by, functions::ACT_ID, scroll)
        .await
        .expect("it scrolls");
    // A script's list, without a word.
    person(&world.caller, functions::SESSIONS_LIST_ID, json!({}))
        .await
        .expect("a list");
    let frame = FrameEventPayload {
        session_id: tab.to_string(),
        frame: String::new(),
        width: 1,
        height: 1,
        frame_seq: 1,
        timestamp: 0,
        while_held: false,
    };
    Emitter::for_iii(world.worker.clone())
        .emit(EventKind::FrameEvent, tab, &frame)
        .await;
}

/// The functions `who` was told of since the last time, once `wanted` of them
/// are there or nothing more came for a while.
async fn heard_by(told: &Told, wanted: &[&str]) -> impl Fn(&str) -> Vec<String> + use<> {
    let functions = |told: &[(&'static str, Value)], who: &str| {
        let mut heard: Vec<String> = told
            .iter()
            .filter(|(target, _)| *target == who)
            .map(|(_, observed)| observed["function_id"].as_str().unwrap().to_string())
            .collect();
        heard.sort();
        heard.dedup();
        heard
    };
    let all_there = || {
        let told = told.lock().unwrap();
        wanted
            .iter()
            .all(|who| functions(&told, who).len() == HEARD.len())
    };
    let _ = timeout(Duration::from_secs(30), async {
        while !all_there() {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    // Nor does anything come a moment later.
    sleep(Duration::from_secs(1)).await;
    let told = std::mem::take(&mut *told.lock().unwrap());
    move |who| functions(&told, who)
}

/// None of `OTHERS` was told of anything since the last time.
async fn others_heard_nothing(told: &Told, of: &str) {
    let heard = heard_by(told, &[]).await;
    for who in OTHERS {
        assert!(heard(who).is_empty(), "{who} heard {of}: {:?}", heard(who));
    }
}

#[tokio::test]
#[should_panic(expected = "observertest::seen heard a call")]
async fn a_target_that_was_told_of_something_is_noticed() {
    let told = Told::default();
    let call = json!({ "function_id": functions::ACT_ID });
    told.lock().unwrap().push((OTHERS[0], call));
    others_heard_nothing(&told, "a call").await;
}

/// A tab in a new profile, "Work", that is open to agents or not.
async fn tab_in_work(world: &World, agents: bool, url: &str) -> String {
    let work = json!({ "name": "Work", "agents": agents });
    let made = world.ask(false, "browser::profiles::create", work).await;
    made.expect("make a profile");
    let start = json!({ "url": url, "profile": "Work" });
    let tab = world.ask(false, "browser::sessions::start", start).await;
    let tab = tab.expect("open a tab")["session_id"].clone();
    tab.as_str().expect("an id").to_string()
}

async fn hold(by: &IIIClient, tab: &str, holder: &str, seconds: u64) -> Result<Value, String> {
    let asked = json!({ "session_id": tab, "holder": holder, "seconds": seconds });
    person(by, "browser::sessions::hold", asked).await
}

/// What whoever is no person asks of a tab: each is refused, with one of `why`.
async fn refused_to_others(world: &World, tab: &str, why: &[&str]) {
    for name in ["code-runner", "harness", ""] {
        let client = world.join(name);
        for (function, more) in [
            ("sessions::hold", json!({ "seconds": 30 })),
            ("handoff::confirm", json!({})),
            ("act", json!({ "action": "scroll", "delta_y": 1 })),
            ("steps", json!({ "steps": [{ "action": "scroll" }] })),
            ("navigate", json!({ "url": "about:blank" })),
            ("screenshot", json!({})),
            ("evaluate", json!({ "expression": "document.title" })),
            ("frame", json!({})),
            ("sessions::stop", json!({})),
        ] {
            // With the person's word, and without any.
            for word in [json!({ "holder": "desk" }), json!({})] {
                if function == "sessions::hold" && word == json!({}) {
                    continue;
                }
                let mut asked = json!({ "session_id": tab });
                for part in [&more, &word] {
                    let part = part.as_object().unwrap().clone();
                    asked.as_object_mut().unwrap().extend(part);
                }
                let answer = person(&client, &format!("browser::{function}"), asked).await;
                let refused = answer.expect_err(function);
                assert!(
                    why.iter().any(|why| refused.contains(why)),
                    "{name:?}, {function}, {word}: {refused}"
                );
            }
        }
        client.shutdown_async().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tab_a_person_has_in_an_open_profile_is_theirs_alone() {
    if !private_home::in_child() {
        return;
    }
    let Some(world) = World::start().await else {
        eprintln!("skipping: `iii` not available");
        return;
    };
    let site = serve_site();
    let tab = tab_in_work(&world, true, &format!("{site}/check")).await;
    let (console, phone) = (world.join("browser:0a1b2c3d"), world.join("iii-app:5f2e"));
    let (somebody, told) = (world.join("somebody"), Told::default());
    listen(&somebody, &told).await;

    let held = hold(&console, &tab, "desk", 60).await.expect("theirs");
    assert_eq!(held["hold"]["yours"], true, "{held}");
    use_tab(
        &world,
        &console,
        &tab,
        &format!("{site}/held"),
        Some("desk"),
    )
    .await;
    let heard = heard_by(&told, &SCREENS).await;
    for who in SCREENS {
        assert_eq!(heard(who).len(), HEARD.len(), "{who}: {:?}", heard(who));
    }
    for who in OTHERS {
        assert!(heard(who).is_empty(), "{who}: {:?}", heard(who));
    }
    hold(&console, &tab, "desk", 60).await.expect("for longer");
    refused_to_others(&world, &tab, &["a person has control", "is for a person"]).await;

    // Another screen looks on, and a worker that calls for others gets no address.
    let list = json!({ "holder": "phone" });
    let listed = person(&phone, "browser::sessions::list", list.clone()).await;
    let listed = listed.expect("a list")["sessions"][0].clone();
    assert_eq!(listed["hold"]["yours"], false, "{listed}");
    assert!(
        listed["url"].as_str().unwrap().ends_with("/held"),
        "{listed}"
    );
    let relay = world.join("code-runner");
    let listed = person(&relay, "browser::sessions::list", list).await;
    let listed = listed.expect("a list")["sessions"][0].clone();
    assert!(listed["hold"].is_object(), "{listed}");
    assert_eq!(listed["url"], "", "{listed}");

    // The profile stays while somebody else has a tab in it.
    for (function, more) in [
        ("browser::profiles::remove", json!({ "confirm": true })),
        ("browser::clear-browser-data", json!({})),
    ] {
        let mut asked = json!({ "profile": "Work", "holder": "phone" });
        let more = more.as_object().unwrap().clone();
        asked.as_object_mut().unwrap().extend(more);
        let refused = person(&phone, function, asked).await.unwrap_err();
        assert!(refused.contains("a person has control"), "{refused}");
    }

    let given = hold(&console, &tab, "desk", 0).await.expect("given back");
    assert!(given["hold"].is_null(), "{given}");
    others_heard_nothing(&told, "what was refused, or the giving back").await;
    use_tab(&world, &world.caller, &tab, &format!("{site}/after"), None).await;
    let everybody = [SCREENS, OTHERS].concat();
    let heard = heard_by(&told, &everybody).await;
    for who in everybody.iter().copied() {
        assert_eq!(heard(who).len(), HEARD.len(), "{who}: {:?}", heard(who));
    }
    // They do hear of a call that fails, so the checks above could have failed.
    let nothing = json!({ "session_id": tab, "action": "click", "ref": "e99" });
    let failed = person(&relay, functions::ACT_ID, nothing).await;
    failed.expect_err("there is no such element");
    let everybody_heard = async {
        let failed = |who: &str| {
            let told = told.lock().unwrap();
            told.iter()
                .any(|(target, call)| *target == who && !call["error"].is_null())
        };
        while !everybody.iter().all(|who| failed(who)) {
            sleep(Duration::from_millis(50)).await;
        }
    };
    let heard = timeout(Duration::from_secs(30), everybody_heard).await;
    heard.expect("a call that failed is told");
    let title = json!({ "session_id": tab, "expression": "document.title" });
    let title = person(&relay, "browser::evaluate", title).await;
    assert_eq!(title.expect("open again")["value"], "nobody");

    for client in [console, phone, relay, somebody] {
        client.shutdown_async().await;
    }
    world.end().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tab_in_a_closed_profile_stays_closed_when_it_is_given_back() {
    if !private_home::in_child() {
        return;
    }
    let Some(world) = World::start().await else {
        eprintln!("skipping: `iii` not available");
        return;
    };
    let site = serve_site();
    let tab = tab_in_work(&world, false, &format!("{site}/check")).await;
    let console = world.join("browser:0a1b2c3d");
    let (somebody, told) = (world.join("somebody"), Told::default());
    listen(&somebody, &told).await;

    for has_it in [true, false] {
        let seconds = if has_it { 60 } else { 0 };
        let held = hold(&console, &tab, "desk", seconds).await.expect("theirs");
        assert_eq!(held["hold"].is_object(), has_it, "{held}");
        let word = has_it.then_some("desk");
        use_tab(&world, &console, &tab, &format!("{site}/go"), word).await;
        let heard = heard_by(&told, &SCREENS).await;
        for who in SCREENS {
            assert_eq!(heard(who).len(), HEARD.len(), "{who}: {:?}", heard(who));
        }
        for who in OTHERS {
            assert!(heard(who).is_empty(), "{has_it}, {who}: {:?}", heard(who));
        }
        // The profile's own refusal comes first: nobody hears that it is held.
        refused_to_others(&world, &tab, &["agents may not use", "is for a person"]).await;
        others_heard_nothing(&told, "what was refused").await;
    }
    for client in [console, somebody] {
        client.shutdown_async().await;
    }
    world.end().await;
}
