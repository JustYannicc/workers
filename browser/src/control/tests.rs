use super::*;

fn agent() -> Caller {
    Caller {
        from: person::Caller::Agent,
        holder: None,
    }
}

fn person(holder: &str) -> Caller {
    Caller {
        from: person::Caller::Other,
        holder: word(Some(holder)),
    }
}

#[tokio::test(start_paused = true)]
async fn only_whoever_has_the_tab_does_anything_there() {
    let control = Arc::new(Control::default());
    assert!(control.refuse(&agent()).is_ok());
    assert_eq!(control.take(30, "desk", false), Taken::Fresh);
    assert_eq!(control.refuse(&agent()), Err(BUSY));
    assert_eq!(control.refuse(&person("phone")), Err(BUSY));
    assert_eq!(control.refuse(&person("")), Err(BUSY));
    assert!(control.refuse(&person("desk")).is_ok());
    // Not even the holder's word passes from anybody who is no person.
    use person::Caller::{Agent, Nameless, Relay};
    for from in [Agent, Relay, Nameless] {
        let guessed = Caller {
            from,
            ..person("desk")
        };
        assert_eq!(control.refuse(&guessed), Err(BUSY), "{from:?}");
        assert!(!control.told(&guessed).unwrap().yours, "{from:?}");
        assert!(control.begin(&guessed, "browser::act").is_err());
    }
}

#[tokio::test(start_paused = true)]
async fn nobody_takes_a_tab_from_whoever_has_it() {
    let control = Control::default();
    control.take(30, "desk", false);
    assert_eq!(control.take(30, "phone", false), Taken::SomebodyElses);
    assert!(!control.renew(30, "phone"));
    assert!(control.leave("phone").is_none());
    assert!(control.told(&person("desk")).unwrap().yours);
    assert!(!control.told(&person("phone")).unwrap().yours);
    let nth = control.leave("desk").unwrap();
    assert!(!control.renew(30, "desk"), "it is being given back");
    assert_eq!(control.refuse(&agent()), Err(BUSY), "not in order yet");
    assert!(control.end(nth));
    assert_eq!(control.take(30, "phone", false), Taken::Fresh);
    assert!(!control.end(nth), "that was the one before");
}

#[tokio::test(start_paused = true)]
async fn a_hold_lasts_a_minute_at_most_unless_it_is_renewed() {
    let control = Control::default();
    control.take(86_400, "desk", false);
    let nth = control.now().unwrap();
    let left = control.until(nth).unwrap() - Instant::now();
    assert!(left <= Duration::from_secs(60), "{left:?}");
    tokio::time::advance(Duration::from_secs(50)).await;
    assert!(control.renew(60, "desk"));
    assert_eq!(control.take(60, "desk", false), Taken::Kept);
    tokio::time::advance(Duration::from_secs(59)).await;
    assert!(!control.lapse(nth), "renewed");
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(control.lapse(nth));
    assert!(!control.renew(60, "desk"), "over, and only taken anew");
    assert!(control.held(), "until the tab is in order");
    tokio::time::advance(PUT_IN_ORDER).await;
    assert!(!control.held(), "whatever keeps it from that");
}

#[tokio::test(start_paused = true)]
async fn a_first_click_takes_the_tab_only_between_an_agents_steps() {
    let control = Arc::new(Control::default());
    let (step, begins) = control.begin(&agent(), "browser::act").unwrap();
    assert!(begins);
    assert_eq!(control.take(60, "desk", true), Taken::AgentActs);
    assert!(!control.held());
    drop(step);
    assert!(control.agent_working(), "one step has just ended");
    let (step, begins) = control.begin(&agent(), "browser::act").unwrap();
    assert!(!begins, "it goes on");
    drop(step);
    assert_eq!(control.take(60, "desk", true), Taken::Fresh);
    assert!(!control.agent_working(), "none follows now");
    tokio::time::advance(AGENT_QUIET).await;
    assert!(!control.agent_working());
}

#[tokio::test(start_paused = true)]
async fn a_step_under_way_ends_first_or_is_named() {
    let control = Arc::new(Control::default());
    let (step, _) = control.begin(&agent(), "browser::act").unwrap();
    let (hangs, _) = control.begin(&agent(), "browser::execute").unwrap();
    control.take(60, "desk", false);
    let ends = tokio::spawn(async move {
        tokio::time::sleep(ENDS_WITHIN / 2).await;
        drop(step);
    });
    let begun = Instant::now();
    let left = control.settled(ENDS_WITHIN).await;
    assert_eq!(left, Some("browser::execute"));
    assert!(begun.elapsed() >= ENDS_WITHIN);
    ends.await.unwrap();
    drop(hangs);
    assert_eq!(control.settled(ENDS_WITHIN).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_script_that_never_ends_keeps_nobody_from_the_tab() {
    let control = Arc::new(Control::default());
    let (script, _) = control.begin(&agent(), "browser::execute").unwrap();
    assert_eq!(control.take(60, "desk", true), Taken::AgentActs);
    script.outlives();
    assert!(control.agent_working(), "it still runs");
    assert_eq!(control.take(60, "desk", true), Taken::Fresh);
    // Named at once: there is nothing to wait for.
    let begun = Instant::now();
    let left = control.settled(ENDS_WITHIN).await;
    assert_eq!(left, Some("browser::execute"));
    assert!(begun.elapsed().is_zero());
}

#[tokio::test(start_paused = true)]
async fn what_the_taker_does_themselves_goes_on() {
    let control = Arc::new(Control::default());
    let (mine, _) = control.begin(&person("desk"), "browser::navigate").unwrap();
    let (theirs, _) = control.begin(&person("phone"), "browser::zoom").unwrap();
    control.take(60, "desk", true);
    assert!(
        mine.may_tell().is_ok(),
        "they typed the address and clicked"
    );
    assert_eq!(theirs.may_tell(), Err(TAKEN_MEANWHILE));
    drop(theirs);
    let begun = Instant::now();
    assert_eq!(control.settled(ENDS_WITHIN).await, None);
    assert!(begun.elapsed().is_zero(), "nobody waits for their own load");
}

#[tokio::test(start_paused = true)]
async fn what_was_read_is_not_told_once_the_tab_was_taken() {
    let control = Arc::new(Control::default());
    let (before, _) = control.begin(&agent(), "browser::screenshot").unwrap();
    assert!(before.may_tell().is_ok());
    control.take(60, "desk", false);
    control.end(control.now().unwrap());
    assert_eq!(before.may_tell(), Err(TAKEN_MEANWHILE), "given back since");
    let (after, _) = control.begin(&agent(), "browser::screenshot").unwrap();
    assert!(after.may_tell().is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_step_that_waited_its_turn_does_nothing_once_the_tab_was_taken() {
    let control = Arc::new(Control::default());
    let turn = Arc::new(tokio::sync::Mutex::new(()));
    let load = turn.clone().lock_owned().await;
    let (step, _) = control.begin(&agent(), "browser::execute").unwrap();
    let waits = tokio::spawn(step::run(Arc::new(step), async move {
        let _turn = turn.lock().await;
        // What the tab does for itself is nobody's step.
        assert!(step::for_the_tab(async { step::go_on() }).await.is_ok());
        step::go_on()
    }));
    tokio::task::yield_now().await;
    control.take(60, "desk", false);
    drop(load);
    assert_eq!(waits.await.unwrap(), Err(TAKEN_BEFORE));
    assert!(step::go_on().is_ok(), "outside of any step");
}

#[tokio::test(start_paused = true)]
async fn a_run_hears_at_once_that_the_tab_was_taken() {
    let control = Arc::new(Control::default());
    let (step, _) = control.begin(&agent(), "browser::run").unwrap();
    let hears = tokio::spawn(step::run(Arc::new(step), step::until_overtaken()));
    tokio::task::yield_now().await;
    assert!(!hears.is_finished());
    control.take(60, "desk", false);
    hears.await.unwrap();
    assert!(control.begin(&agent(), "browser::run").is_err());
}

#[tokio::test(start_paused = true)]
async fn whoever_waits_for_the_tab_hears_when_it_is_free() {
    let control = Arc::new(Control::default());
    control.free().await;
    control.take(10, "desk", false);
    let waits = tokio::spawn({
        let control = control.clone();
        async move { control.free().await }
    });
    tokio::task::yield_now().await;
    assert!(!waits.is_finished());
    control.end(control.now().unwrap());
    waits.await.unwrap();
    // Whatever keeps a hold from being ended in order.
    control.take(10, "desk", false);
    let begun = Instant::now();
    control.free().await;
    assert!(begun.elapsed() >= Duration::from_secs(10) + PUT_IN_ORDER);
}

#[test]
fn a_holder_needs_a_word() {
    assert_eq!(word(Some(" desk ")).as_deref(), Some("desk"));
    assert_eq!(word(Some("  ")), None);
    assert_eq!(word(Some(&"w".repeat(MAX_HOLDER_LEN + 1))), None);
    assert_eq!(word(None), None);
}

#[tokio::test(start_paused = true)]
async fn nobody_takes_a_tab_while_it_closes_and_none_closes_under_their_hands() {
    let control = Arc::new(Control::default());
    let closing = control.close(None).unwrap();
    let again = control.close(None).unwrap();
    assert_eq!(control.take(60, "desk", false), Taken::Closes);
    drop(closing);
    assert_eq!(control.take(60, "desk", false), Taken::Closes);
    let taken = async {
        control.closed().await;
        control.take(60, "desk", false)
    };
    let ends = async { drop(again) };
    assert_eq!(tokio::join!(taken, ends).0, Taken::Fresh);

    assert!(control.close(None).is_err(), "it is theirs");
    assert!(control.close(Some(&person("phone"))).is_err());
    let theirs = control.close(Some(&person("desk"))).unwrap();
    assert_eq!(control.take(60, "desk", false), Taken::Kept, "goes on");
    drop(theirs);
}

#[tokio::test(start_paused = true)]
async fn what_waited_in_line_when_the_tab_was_given_back_is_still_theirs() {
    let control = Control::default();
    assert!(!control.theirs_at(None) && !control.theirs_at(Some(0)));
    let before = control.turns();
    control.take(60, "desk", false);
    let taken = control.turns();
    assert_ne!(before, taken);
    assert!(control.theirs_at(Some(now_ms() + 60_000)), "they have it");
    control.end(control.now().unwrap());
    assert_ne!(control.turns(), taken);
    let now = now_ms();
    assert!(control.theirs_at(Some(now - 1_000)));
    assert!(!control.theirs_at(Some(now + 1_000)));
    // Without a time: for a while, however long the line is after that.
    assert!(control.theirs_at(None));
    tokio::time::advance(READ_WITHIN).await;
    assert!(!control.theirs_at(None));
    assert!(control.theirs_at(Some(now - 1_000)), "it was read late");
}
