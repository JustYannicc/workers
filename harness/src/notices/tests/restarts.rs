//! A restart in the middle of each wait: nothing rings twice, and nothing that
//! needs the person is forgotten.

use super::*;

/// Past the question: told on the console, or on the phone.
#[test]
fn n18_nothing_rings_a_second_time() {
    let mut told = world();
    told.awake = vec!["mac"];
    told.present("mac", 0, &[]);
    for mut w in [told, with_phone(PhoneChoice::All)] {
        w.waits("a", &["q1"])
            .ended("b", Kind::Failed)
            .at(10 * SECOND);
        answer_all(&mut w);
        let (rings, calls) = (w.rings().len(), w.phoned().len());
        w.restart().waits("a", &["q1"]);
        w.at(20 * SECOND).present("mac", HOUR, &[]);
        w.at(HOUR);
        assert_eq!(w.rings().len(), rings);
        assert_eq!(w.phoned().len(), calls);
        assert_eq!(w.state.notices().len(), 2);
    }
}

/// Every call that is under way is answered with "sent".
fn answer_all(w: &mut World) {
    let calls: Vec<phone::Call> = w.calls().iter().map(|(_, call)| (*call).clone()).collect();
    for call in calls {
        w.hear(Event::Phone {
            id: call.id,
            call: (call.op, call.revision),
            answer: Answer::Sent,
        });
    }
}

#[test]
fn n18_what_was_settled_meanwhile_goes() {
    let mut w = world();
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(10 * SECOND);
    let shown = w.state.notices().remove(0);
    w.restart_with(vec![("a".into(), Items::new())]);
    assert_eq!(w.taken_back(), 1);
    assert!(w.state.notices().is_empty());
    assert!(w.state.revision > shown.revision);
}

/// In the two seconds of patience, and in the four of a bundle.
#[test]
fn n18_a_restart_before_anybody_was_told() {
    let mut w = world();
    w.waits("a", &["q1"]).ended("b", Kind::Done).at(SECOND);
    w.restart().waits("a", &["q1"]);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).at(MINUTE);
    let rings: Vec<(i64, Kind)> = w.rings().iter().map(|r| (r.0, r.2)).collect();
    assert_eq!(
        rings,
        [(2 * SECOND, Kind::NeedsYou), (4 * SECOND, Kind::Done)]
    );
}

/// While a schedule's conversation waits for its run. The word of the run may
/// have been lost with the process: then it is shown.
#[test]
fn n18_a_restart_while_a_run_is_waited_for() {
    for (word, rings) in [
        (Some(Run::Over { quiet: true }), 0),
        (Some(Run::Over { quiet: false }), 1),
        (None, 1),
    ] {
        let mut w = world();
        w.awake = vec!["mac"];
        w.ended_as("a", Kind::Done, false, Some("s"))
            .at(5 * SECOND)
            .restart()
            .present("mac", 0, &[]);
        if let Some(run) = word {
            w.run("s", run);
        }
        w.at(HOUR);
        assert_eq!(w.rings().len(), rings, "{word:?}");
    }
}

/// The console was asked, and its word finds no harness. It says it again, or
/// the phone gets it.
#[test]
fn n18_n32_a_restart_while_a_console_is_waited_for() {
    for says_it_again in [true, false] {
        let mut w = with_phone(PhoneChoice::NeedsYou);
        w.present("mac", 0, &[]).waits("a", &["q1"]).at(5 * SECOND);
        let notice = w.last_shown().0.clone();
        w.at(9 * SECOND).restart().waits("a", &["q1"]);
        w.at(18 * SECOND);
        assert!(w.phoned().is_empty());
        if says_it_again {
            w.hear(Event::Shown {
                device: "mac".into(),
                id: notice.id,
                revision: notice.revision,
            });
        }
        w.at(HOUR);
        assert_eq!(w.rings().len(), 1);
        let at = if says_it_again { 122 } else { 19 };
        assert_eq!(w.phoned(), [(at * SECOND, Op::Send)]);
    }
}

/// A send was under way: nobody can say whether it rang, so not again. The
/// consoles show it.
#[test]
fn n18_n19_a_restart_while_a_send_is_under_way() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.waits("a", &["q1"]).at(5 * SECOND);
    assert_eq!(w.phoned().len(), 1);
    w.restart().waits("a", &["q1"]);
    assert!(w.last_shown().2, "on every console");
    w.at(HOUR);
    assert_eq!(w.phoned().len(), 1);
}

/// The same, and it was answered while the harness was away: a console that
/// showed it once doesn't ring for it, and the phone is told to take it back.
#[test]
fn n17_n18_a_send_cut_off_and_settled_meanwhile() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(12 * SECOND);
    assert_eq!(
        w.phoned().len(),
        1,
        "the console did not say that it showed it"
    );
    let notice = w.last_shown().0.clone();
    w.awake = vec!["mac"];
    w.hear(Event::Shown {
        device: "mac".into(),
        id: notice.id,
        revision: notice.revision,
    });
    let rings = w.rings().len();
    w.restart_with(vec![("a".into(), Items::new())]);
    assert_eq!(w.rings().len(), rings);
    assert!(w.state.notices().is_empty());
    let last = w.phoned().last().copied();
    assert_eq!(last, Some((12 * SECOND, Op::TakeBack)));
}

/// Between two tries of what was refused.
#[test]
fn n18_n37_a_restart_between_two_tries() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.waits("a", &["q1"]).at(2 * SECOND);
    w.phone_says(Answer::Refused).at(10 * SECOND);
    w.restart().waits("a", &["q1"]).at(HOUR);
    assert_eq!(
        w.phoned(),
        [(2 * SECOND, Op::Send), (22 * SECOND, Op::Send)]
    );
}

/// While a take-back is under way: it is over with that, rung or not.
#[test]
fn n18_a_restart_while_a_take_back_is_under_way() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.waits("a", &["q1"]).at(2 * SECOND);
    w.phone_says(Answer::Sent).waits("a", &[]);
    assert_eq!(w.phoned().len(), 2);
    w.restart().at(HOUR);
    assert_eq!(w.phoned().len(), 2);
    assert!(w.state.phone.is_empty());
}

/// Nobody reacted, and the two minutes end in another process.
#[test]
fn n13_n18_a_restart_within_the_two_minutes() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(MINUTE);
    w.restart().waits("a", &["q1"]).at(HOUR);
    assert_eq!(w.phoned(), [(122 * SECOND, Op::Send)]);
}

/// On screen when the harness went. After it nobody counts as there.
#[test]
fn n10_n35_a_restart_with_it_on_screen() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.present("mac", 0, &["a"])
        .waits("a", &["q1"])
        .at(5 * SECOND);
    assert!(w.is_silent());
    w.restart().waits("a", &["q1"]).at(HOUR);
    assert_eq!(w.phoned(), [(120 * SECOND, Op::Send)]);
}

#[test]
fn n35_after_a_restart_nobody_counts_as_there() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).restart();
    w.waits("a", &["q1"]).at(10 * SECOND);
    assert_eq!(w.phoned(), [(2 * SECOND, Op::Send)]);
    assert!(w.rings().is_empty());
}

/// And without a phone: a console that is open but did not say so yet shows
/// it, says that, and then makes the sound, once.
#[test]
fn n35_n36_after_a_restart_without_a_phone() {
    let mut w = world();
    w.awake = vec!["desk", "mac"];
    w.present("mac", HOUR, &[])
        .present("desk", HOUR, &[])
        .restart();
    w.waits("a", &["q1"]).at(HOUR);
    assert_eq!(w.rings().len(), 1, "{:?}", w.log);
    assert_eq!(w.rings()[0].0, 2 * SECOND);
}

/// Nobody was there at all: the first console that comes rings, once for all.
#[test]
fn n36_nobody_there_and_no_phone() {
    let mut w = world();
    w.waits("a", &["q1"]).waits("b", &["q2"]).at(HOUR);
    assert!(w.rings().is_empty());
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).at(2 * HOUR).present("mac", 0, &[]);
    assert_eq!(w.rings().len(), 1);
    assert_eq!(w.state.notices().len(), 2);
}

/// The gate restarts: what it holds goes and comes back with the same ids. It
/// shows again without a sound, and the phone gets it if nobody reacts.
#[test]
fn what_was_told_and_comes_back_does_not_ring() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(10 * SECOND);
    w.waits("a", &[]).at(20 * SECOND).waits("a", &["q1"]);
    assert_eq!(w.rings().len(), 1);
    assert_eq!(w.last_shown().1, None);
    assert_eq!(w.state.notices().len(), 1);
    w.at(HOUR);
    assert_eq!(w.phoned(), [(140 * SECOND, Op::Send)]);
}

/// An answer the agent did not take has the card's id, and is news.
#[test]
fn an_answer_that_was_not_taken_is_news() {
    let mut w = world();
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(10 * SECOND);
    let mut failed = items(&["q1"]);
    failed.get_mut("q1").unwrap().kind = ItemKind::RelayFailed;
    let chat = "a".to_owned();
    w.hear(Event::Waits {
        chat,
        items: failed,
    })
    .at(20 * SECOND);
    assert_eq!(w.rings().len(), 2);
}

/// The state on disk is lost: the revision rises all the same, and what waits
/// shows without a sound.
#[test]
fn the_revision_rises_when_the_state_is_lost() {
    let mut w = world();
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(10 * SECOND);
    let before = w.state.revision;
    let waits = [items(&["q1"])];
    w.state = State::unknown_past(waits.iter(), T0 + w.now);
    w.at(11 * SECOND).waits("a", &["q1"]);
    assert!(w.state.revision > before);
    assert_eq!(w.rings().len(), 1);
    assert_eq!(w.state.notices().len(), 1);
}

/// Two changes in one millisecond are two revisions.
#[test]
fn every_change_is_a_revision_of_its_own() {
    let mut w = world();
    w.waits("a", &["q1"]).waits("b", &["q2"]).at(2 * SECOND);
    let revisions: Vec<u64> = w.state.notices().iter().map(|n| n.revision).collect();
    assert_eq!(revisions.len(), 2);
    assert!(revisions[0] < revisions[1]);
    assert!(revisions[0] >= (T0 + 2 * SECOND) as u64);
}

/// What a chat ended with is forgotten after a day, what waits is not.
#[test]
fn a_day_later_only_what_waits_is_left() {
    let mut w = world();
    w.waits("a", &["q1"]).ended("b", Kind::Failed).at(HOUR);
    assert_eq!(w.state.notices().len(), 2);
    w.at(50 * HOUR).waits("a", &["q1"]);
    let kinds: Vec<Kind> = w.state.notices().iter().map(|n| n.kind).collect();
    assert_eq!(kinds, [Kind::NeedsYou]);
    assert!(w.rings().is_empty());
}
