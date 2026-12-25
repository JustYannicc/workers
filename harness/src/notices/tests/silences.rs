//! Devices that go silent and come back, a phone that goes away, a clock that is
//! set back: the ways in which something that waits could be told to nobody, or
//! without end.

use super::*;

/// The console was given up, and shows it after all: it rings for it, once.
#[test]
fn a_console_that_speaks_late() {
    let mut w = world();
    w.present("laptop", 0, &[])
        .waits("a", &["q1"])
        .at(11 * SECOND);
    w.awake = vec!["laptop"];
    w.at(HOUR);
    let laptop = |at: i64| (at, "laptop", Kind::NeedsYou);
    assert_eq!(w.rings(), [laptop(2 * SECOND), laptop(12 * SECOND)]);
}

/// Everything is off on every device: each shows it, and that is all.
#[test]
fn with_every_device_off_it_is_shown_once() {
    let mut w = world();
    w.awake = vec!["mac", "tablet"];
    w.present_as("mac", 0, &[], SILENT);
    w.present_as("tablet", HOUR, &[], SILENT);
    w.waits("a", &["q1"]).at(HOUR);
    assert_eq!(w.log.len(), 1);
    assert!(w.last_shown().2, "on every console");
}

/// The connection was gone for half a minute, and the question came meanwhile.
#[test]
fn a_laptop_that_is_back_soon_rings() {
    let mut w = world();
    w.present("laptop", 0, &[]).at(10 * SECOND);
    w.waits("a", &["q1"]).at(40 * SECOND);
    w.awake = vec!["laptop"];
    w.present("laptop", 0, &[]).at(HOUR);
    let laptop = |at: i64| (at, "laptop", Kind::NeedsYou);
    assert_eq!(w.rings(), [laptop(12 * SECOND), laptop(40 * SECOND)]);
}

/// A console that says every half minute that it is there, and never that it
/// showed anything, does not ring for ever.
#[test]
fn a_console_that_never_says_it_showed_it() {
    let mut w = world();
    w.waits("a", &["q1"]);
    for half in 1..120 {
        w.present("odd", 0, &[]).at(half * 30 * SECOND);
    }
    assert_eq!(w.rings().len(), 3);
    // Back after a while, it does say so, and rings.
    w.at(2 * HOUR);
    w.awake = vec!["odd"];
    w.present("odd", 0, &[]).at(3 * HOUR);
    assert_eq!(w.rings().len(), 4);
}

/// The question was seen, and the turn fails while it still waits: that is told
/// when the question is settled.
#[test]
fn a_failure_waits_for_the_question() {
    for kind in [Kind::Failed, Kind::Limit] {
        let mut w = world();
        w.awake = vec!["mac"];
        w.present("mac", 0, &[]).waits("a", &["q1"]).at(10 * SECOND);
        w.ended("a", kind).at(HOUR);
        assert_eq!(w.rings().len(), 1);
        w.waits("a", &[]).at(2 * HOUR);
        assert_eq!(w.rings().len(), 2);
        assert_eq!(w.rings()[1], (HOUR + 2 * SECOND, "mac", kind));
    }
}

/// The answer starts the next turn, or the person looked at it meanwhile.
#[test]
fn a_failure_that_waited_may_be_no_news() {
    for looks in [true, false] {
        let mut w = world();
        w.awake = vec!["mac"];
        w.present("mac", 0, &[]).waits("a", &["q1"]).at(10 * SECOND);
        w.ended("a", Kind::Failed).at(HOUR);
        if looks {
            w.present("mac", 0, &["a"]).at(HOUR + MINUTE);
            w.waits("a", &[]);
        } else {
            w.waits("a", &[]).at(HOUR + SECOND);
            w.started("a");
        }
        w.at(2 * HOUR);
        assert_eq!(w.rings().len(), 1);
        assert!(w.state.notices().is_empty());
    }
}

/// On screen with nobody there, and at two minutes there is no phone any more.
#[test]
fn the_phone_goes_away_before_its_turn() {
    for switched_off in [true, false] {
        let mut w = with_phone(PhoneChoice::NeedsYou);
        w.awake = vec!["mac"];
        w.present("mac", 10 * SECOND, &["a"]);
        w.waits("a", &["q1"]).at(MINUTE);
        assert!(w.is_silent());
        if switched_off {
            w.rules.wants = PhoneChoice::Off;
        } else {
            w.rules.there = false;
        }
        w.at(10 * MINUTE);
        assert_eq!(w.rings(), [(2 * MINUTE, "mac", Kind::NeedsYou)]);
        assert!(w.last_shown().2, "on every console");
        assert!(w.phoned().is_empty());
        // One that was only away gets it when it is back.
        w.rules.there = true;
        w.at(HOUR);
        assert_eq!(w.phoned().len(), if switched_off { 0 } else { 1 });
    }
}

/// A console rang, nobody reacted, and the phone may not have it: then the other
/// consoles show it too, without a sound.
#[test]
fn the_phone_fails_after_a_console_rang() {
    for answer in [Answer::Unknown, Answer::Refused] {
        let mut w = with_phone(PhoneChoice::NeedsYou);
        w.awake = vec!["desk", "mac"];
        w.present("desk", HOUR, &[]).present("mac", 0, &[]);
        w.waits("a", &["q1"]).at(125 * SECOND);
        assert!(!w.last_shown().2);
        w.phone_says(answer);
        assert_eq!(w.last_shown().1, None);
        assert!(w.last_shown().2, "on every console");
        w.at(3 * MINUTE);
        assert_eq!(w.rings().len(), 1);
    }
}

/// The clock is set back by an hour in the two seconds of patience, with a
/// device in use.
#[test]
fn a_clock_that_is_set_back() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(SECOND);
    w.set_back(HOUR).at(MINUTE - HOUR);
    // Nobody can say any more when the device was used.
    assert_eq!(w.phoned(), [(2 * SECOND - HOUR, Op::Send)]);
    assert!(w.rings().is_empty());
}

/// Every wait of a notice goes on for as long as it had left.
#[test]
fn a_clock_that_is_set_back_makes_no_wait_longer() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(MINUTE);
    w.set_back(HOUR).at(0);
    assert_eq!(w.phoned(), [(122 * SECOND - HOUR, Op::Send)]);
    w.phone_says(Answer::Refused);
    // The first two minutes of trying are over: 40 seconds.
    w.set_back(HOUR).at(39 * SECOND - HOUR);
    assert_eq!(w.phoned().len(), 1);
    w.at(41 * SECOND - HOUR);
    assert_eq!(w.phoned().len(), 2);
}

/// It was seen on one device while another one is still waited for.
#[test]
fn what_was_noticed_is_told_nowhere_else() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.present("laptop", 0, &[])
        .waits("a", &["q1"])
        .at(5 * SECOND);
    w.awake = vec!["desk"];
    w.present("desk", 0, &["a"]).at(HOUR);
    assert_eq!(w.rings(), [(2 * SECOND, "laptop", Kind::NeedsYou)]);
    assert!(w.phoned().is_empty());
}

/// Several wait, and the console that comes back is gone again at once: none of
/// them counts as told.
#[test]
fn every_one_that_waits_has_to_be_shown() {
    let mut w = world();
    w.waits("a", &["q1"]).waits("b", &["q2"]).at(HOUR);
    w.present("mac", 0, &[]).at(HOUR + 5 * MINUTE);
    assert!(w.state.nobody_heard(0) && w.state.nobody_heard(1));
    let before = w.rings().len();
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).at(2 * HOUR);
    assert_eq!(w.rings().len(), before + 1, "one sound for both");
    assert!(!w.state.nobody_heard(0) && !w.state.nobody_heard(1));
}

fn not_taken(raised_at: i64) -> Event {
    let kind = ItemKind::RelayFailed;
    let waiting = Waiting { kind, raised_at };
    Event::Waits {
        chat: "a".into(),
        items: Items::from([("q1".into(), waiting)]),
    }
}

/// An answer the agent did not take, sent again, and not taken again.
#[test]
fn an_answer_that_is_not_taken_twice_is_news_twice() {
    let mut w = world();
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).hear(not_taken(1)).at(10 * SECOND);
    w.hear(not_taken(1)).waits("a", &[]).at(20 * SECOND);
    assert_eq!(w.rings().len(), 1);
    w.hear(not_taken(2)).at(30 * SECOND);
    assert_eq!(w.rings().len(), 2);
}

/// It went before anybody heard it. Back again, it is as new as it was.
#[test]
fn what_nobody_heard_is_new_when_it_comes_back() {
    let mut w = world();
    w.waits("a", &["q1"]).at(10 * SECOND);
    w.waits("a", &[]).at(20 * SECOND);
    w.waits("a", &["q1"]).at(30 * SECOND);
    assert!(w.rings().is_empty());
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).at(MINUTE);
    assert_eq!(w.rings(), [(30 * SECOND, "mac", Kind::NeedsYou)]);
}

/// The phone refuses to take it back for a day: then that is left alone.
#[test]
fn a_take_back_that_never_works_is_forgotten() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.waits("a", &["q1"]).at(2 * SECOND);
    w.phone_says(Answer::Sent).waits("a", &[]);
    let mut tries = 0;
    while !w.state.phone.is_empty() && tries < 1_000 {
        w.phone_says(Answer::Refused);
        let next = w.now + 10 * MINUTE;
        w.at(next);
        tries += 1;
    }
    assert!(w.state.phone.is_empty());
    assert!(w.now > 23 * HOUR && w.now < 25 * HOUR);
}

/// Something new in a notice that is out, while it is on screen on one device
/// and another one comes: told there, it is not told again a minute later.
#[test]
fn on_screen_here_and_told_there() {
    let mut w = world();
    w.awake = vec!["desk", "mac"];
    w.waits("a", &["q1"]).at(10 * SECOND);
    w.present("mac", 10 * SECOND, &["a"]);
    w.waits("a", &["q1", "q2"]).at(20 * SECOND);
    let revision = w.last_shown().0.revision;
    w.present("desk", 0, &[]).at(HOUR);
    let rings = |action: &Action| match action {
        Action::Show {
            notice,
            ring: Some(_),
            ..
        } => notice.revision == revision,
        _ => false,
    };
    let rang = w.log.iter().filter(|(_, action)| rings(action)).count();
    assert_eq!(rang, 1);
}

/// N29: what is done in quiet hours with nobody there makes no sound anywhere.
/// It is told when somebody is there again, whether the console was away or only
/// not in use.
#[test]
fn n29_done_in_quiet_hours_is_told_afterwards() {
    for until in [8 * HOUR, 20 * SECOND] {
        let mut w = with_phone(PhoneChoice::All);
        w.rules.quiet = true;
        w.awake = vec!["desk"];
        w.present("desk", HOUR, &[]).ended("a", Kind::Done);
        w.at(5 * SECOND).ended("b", Kind::Done).at(until);
        assert!(w.rings().is_empty() && w.phoned().is_empty());
        w.present("desk", 0, &[]).at(until + MINUTE);
        assert_eq!(w.rings(), [(until, "desk", Kind::Done)]);
        assert_eq!(w.last_shown().0.chats, ["a", "b"]);
    }
}
