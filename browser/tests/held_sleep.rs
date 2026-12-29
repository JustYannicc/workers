//! What automatic sleep may do before, during and after a person takes a tab.
#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use browser::control::{Caller, Taken};
use browser::session::OpenRequest;
use chromiumoxide::cdp::js_protocol::runtime::{AddBindingParams, EventBindingCalled};
use futures::StreamExt;
use tokio::time::{sleep, timeout};

#[path = "support/private_home.rs"]
mod private_home;
#[path = "support/profile_worker.rs"]
mod profile_worker;
#[path = "support/profile_world.rs"]
mod profile_world;

use profile_worker::{open, title, worker};
use profile_world::{Scratch, serve_site};

#[tokio::test]
async fn a_private_tab_in_use_makes_room_for_neither_a_tab_nor_a_browser() {
    if !private_home::in_child() {
        return;
    }
    let scratch = Scratch::new();
    let site = serve_site();
    let (sessions, _) = worker(&scratch, |cfg| {
        cfg.max_sessions = 1;
        cfg.max_browsers = 1;
    });
    let work = sessions.profiles.create("Work", true, 0).unwrap();
    let (tab, ..) = sessions
        .open(OpenRequest {
            incognito: true,
            url: Some(site.clone()),
            ..OpenRequest::default()
        })
        .await
        .unwrap();
    let control = &tab.tab.control;
    assert_eq!(control.take(60, "desk", false), Taken::Fresh);
    let other = open(&sessions, None, site).await;
    assert_eq!(sessions.live_count(), 2);
    let request = OpenRequest {
        profile: Some(work.id),
        ..OpenRequest::default()
    };
    let Err(error) = sessions.open(request).await else {
        panic!("the browser of a held tab made room");
    };
    assert!(error.contains("max_browsers"), "{error}");
    assert!(
        sessions.get(&other.id).is_some(),
        "its neighbour stayed too"
    );
    assert!(Arc::ptr_eq(&sessions.get(&tab.id).unwrap(), &tab));
    assert_eq!(title(&tab).await, "nobody");
    control.end(control.now().unwrap());
    sessions.stop_all().await;
}

#[tokio::test]
async fn the_idle_timer_asks_neither_a_holder_nor_their_unfinished_step() {
    if !private_home::in_child() {
        return;
    }
    let scratch = Scratch::new();
    let (sessions, _) = worker(&scratch, |cfg| cfg.inactive_after_ms = 0);
    let site = serve_site();
    let tab = open(&sessions, None, site.clone()).await;
    tab.page
        .evaluate_expression("window.asked = false; onbeforeunload = () => { asked = true }; true")
        .await
        .unwrap();
    let control = &tab.tab.control;
    assert_eq!(control.take(60, "desk", false), Taken::Fresh);
    // The other tab has a later deadline. Wait for it instead of guessing
    // how long it takes the timers to run.
    let other = open(&sessions, None, site).await;
    let mut config = (*sessions.config.load_full()).clone();
    config.inactive_after_ms = 250;
    sessions.config.store(Arc::new(config));
    sessions.config_changed();
    timeout(Duration::from_secs(10), async {
        while sessions.get(&other.id).is_some() {
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("the idle timer ran");
    assert!(sessions.get(&tab.id).is_some());
    let person = Caller {
        from: browser::person::Caller::Other,
        holder: Some("desk".into()),
    };
    let (step, _) = control.begin(&person, "browser::act").unwrap();
    control.end(control.now().unwrap());
    sessions.sleep(&tab.id, "idle").await;
    assert!(sessions.get(&tab.id).is_some());
    let asked = tab.page.evaluate_expression("window.asked").await.unwrap();
    assert!(!asked.into_value::<bool>().unwrap());
    drop(step);
    sessions.sleep(&tab.id, "idle").await;
    assert!(sessions.get(&tab.id).is_none());
    sessions.stop_all().await;
}

#[tokio::test]
async fn taking_the_tab_during_beforeunload_invalidates_the_answer() {
    if !private_home::in_child() {
        return;
    }
    let scratch = Scratch::new();
    let (sessions, told) = worker(&scratch, |cfg| cfg.inactive_after_ms = 0);
    let tab = open(&sessions, None, format!("{}/resume", serve_site())).await;
    let mut calls = tab
        .page
        .event_listener::<EventBindingCalled>()
        .await
        .unwrap();
    tab.page
        .execute(AddBindingParams::new("asked"))
        .await
        .unwrap();
    tab.page
        .evaluate_expression(
            "sessionStorage.test = ['only', 'in', 'memory'].join('-');
             scrollTo(0, 700);
             onbeforeunload = () => {
                 asked('');
                 const until = performance.now() + 75;
                 while (performance.now() < until) {}
             }; true",
        )
        .await
        .unwrap();
    let control = &tab.tab.control;
    for give_back in [false, true] {
        let answer = sessions.sleep(&tab.id, "idle");
        tokio::pin!(answer);
        // The binding reaches us on the same connection before the answer.
        // Poll it first even if both have arrived by the time we run.
        tokio::select! {
            biased;
            () = async {
                loop {
                    if calls.next().await.unwrap().name == "asked" {
                        break;
                    }
                }
            } => {}
            () = &mut answer => panic!("the sleep check ended before the page was asked"),
        }
        assert_eq!(control.take(60, "desk", false), Taken::Fresh);
        if give_back {
            control.end(control.now().unwrap());
        }
        answer.await;
        assert!(Arc::ptr_eq(&sessions.get(&tab.id).unwrap(), &tab));
        if !give_back {
            assert!(control.drives("desk"));
            control.end(control.now().unwrap());
        }
    }
    let state = tab
        .page
        .evaluate_expression("scrollY === 700 && sessionStorage.test === 'only-in-memory'")
        .await
        .unwrap();
    assert!(state.into_value::<bool>().unwrap());
    // Without a takeover the same answer really does let the tab sleep.
    sessions.sleep(&tab.id, "idle").await;
    assert!(sessions.get(&tab.id).is_none());
    sessions.stop_all().await;
    assert!(
        told.0
            .lock()
            .unwrap()
            .iter()
            .all(|(_, event)| !event.to_string().contains("only-in-memory"))
    );
}
