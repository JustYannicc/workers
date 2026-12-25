//! Who gets it, with several devices and a phone, and what happens when nobody
//! says that it was shown.

use super::*;

#[test]
fn n10_on_screen_with_somebody_there_it_makes_none() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["mac", "tablet"];
    w.present("mac", 0, &["a"])
        .present("tablet", HOUR, &[])
        .ended("a", Kind::Done)
        .waits("a", &["q1"])
        .at(20 * SECOND)
        .present("mac", 0, &["a"])
        .at(HOUR);
    assert!(w.is_silent(), "{:?}", w.log);
}

/// On screen, and nobody touches that device: it isn't seen, and the phone gets
/// it two minutes after it came.
#[test]
fn n10_n13_on_screen_with_nobody_there_goes_to_the_phone() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.awake = vec!["mac"];
    w.present("mac", 10 * SECOND, &["a"])
        .waits("a", &["q1"])
        .at(119 * SECOND);
    assert!(w.is_silent(), "{:?}", w.log);
    w.at(HOUR);
    assert_eq!(w.phoned(), [(120 * SECOND, Op::Send)]);
    assert!(w.rings().is_empty());
}

/// The same without a phone: every console shows it, once with a sound.
#[test]
fn n10_n36_on_screen_with_nobody_there_and_no_phone() {
    let mut w = world();
    w.awake = vec!["mac"];
    w.present("mac", 10 * SECOND, &["a"])
        .waits("a", &["q1"])
        .at(HOUR);
    assert_eq!(w.rings(), [(50 * SECOND + 1, "mac", Kind::NeedsYou)]);
    assert!(w.last_shown().2, "on every console");
}

#[test]
fn n11_only_the_device_in_use_rings() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["desk", "laptop", "tablet"];
    w.present("desk", HOUR, &["a"])
        .present("tablet", 5 * MINUTE, &[])
        .present("laptop", 30 * SECOND, &["b"])
        .ended("a", Kind::Done)
        .at(MINUTE);
    assert_eq!(w.rings(), [(4 * SECOND, "laptop", Kind::Done)]);
    assert!(!w.last_shown().2, "nowhere else");
    assert!(w.phoned().is_empty());
}

/// An open tab alone is never in use, whatever it has on screen.
#[test]
fn n12_n33_with_nobody_there_it_is_the_phone_at_once() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["desk", "laptop"];
    w.present("desk", 3 * HOUR, &["a"])
        .present("laptop", 5 * MINUTE, &[])
        .waits("a", &["q1"])
        .ended("b", Kind::Done)
        .at(MINUTE);
    assert_eq!(w.phoned(), [(2 * SECOND, Op::Send), (4 * SECOND, Op::Send)]);
    assert!(w.rings().is_empty());
}

#[test]
fn n12_without_a_phone_the_one_used_last_rings() {
    // Neither was heard of for long: an idle console says nothing.
    let mut w = world();
    w.awake = vec!["desk", "laptop"];
    w.present("desk", HOUR, &[])
        .present("laptop", 5 * MINUTE, &[]);
    w.at(HOUR).ended("a", Kind::Done).at(HOUR + MINUTE);
    assert_eq!(w.rings(), [(HOUR + 4 * SECOND, "laptop", Kind::Done)]);
}

#[test]
fn n12_a_phone_that_wants_no_done_leaves_it_to_the_devices() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.awake = vec!["desk"];
    w.present("desk", HOUR, &[]).ended("a", Kind::Done).at(HOUR);
    assert_eq!(w.rings(), [(4 * SECOND, "desk", Kind::Done)]);
    assert!(w.phoned().is_empty());
}

#[test]
fn n13_n34_nobody_reacts_for_two_minutes() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["mac"];
    w.present("mac", 5 * SECOND, &[])
        .waits("a", &["q1"])
        .ended("b", Kind::Done)
        .at(HOUR);
    assert_eq!(w.rings().len(), 2);
    // The question goes to the phone too, once. What is done does not.
    assert_eq!(w.phoned(), [(122 * SECOND, Op::Send)]);
}

#[test]
fn n34_a_touch_after_it_and_the_phone_stays_silent() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["mac"];
    w.present("mac", 5 * SECOND, &[])
        .waits("a", &["q1"])
        .at(30 * SECOND)
        .present("mac", 0, &["b"])
        .at(HOUR);
    assert!(w.phoned().is_empty());
    assert_eq!(w.state.notices().len(), 1, "it stays until it is settled");
}

/// The same touch, said again and a little slower on its way, is none.
#[test]
fn n34_a_slow_word_of_an_old_touch_is_no_reaction() {
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["mac"];
    w.present("mac", 0, &[]).waits("a", &["q1"]).at(30 * SECOND);
    w.present("mac", 27_500, &[]).at(HOUR);
    assert_eq!(w.phoned().len(), 1);
}

/// The laptop was closed a moment ago, with the console in front.
#[test]
fn n32_a_device_that_does_not_say_it_showed_it() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.present("laptop", 20 * SECOND, &[])
        .waits("a", &["q1"])
        .at(HOUR);
    assert_eq!(w.rings(), [(2 * SECOND, "laptop", Kind::NeedsYou)]);
    assert_eq!(w.phoned(), [(12 * SECOND, Op::Send)]);
}

/// Without a phone, the next device rings, and in the end nobody is asked in
/// circles.
#[test]
fn n32_without_a_phone_the_next_device_rings() {
    let mut w = world();
    w.awake = vec!["desk"];
    w.present("desk", HOUR, &[])
        .present("laptop", 20 * SECOND, &[])
        .waits("a", &["q1"])
        .at(HOUR);
    let rings: Vec<(i64, &str)> = w.rings().iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(rings, [(2 * SECOND, "laptop"), (12 * SECOND, "desk")]);
}

#[test]
fn n32_a_console_that_closes_is_not_waited_for() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.present("laptop", 0, &[])
        .waits("a", &["q1"])
        .at(5 * SECOND);
    w.gone("laptop");
    assert_eq!(w.phoned(), [(5 * SECOND, Op::Send)]);
}

/// The word of the console comes after the phone was called: nobody is told
/// twice more.
#[test]
fn n32_a_late_word_changes_nothing() {
    let mut w = with_phone(PhoneChoice::NeedsYou);
    w.present("laptop", 0, &[])
        .waits("a", &["q1"])
        .at(13 * SECOND);
    w.phone_says(Answer::Sent);
    let notice = w.state.notices().remove(0);
    let told = w.log.len();
    for revision in [notice.revision, notice.revision - 1] {
        w.hear(Event::Shown {
            device: "laptop".into(),
            id: notice.id.clone(),
            revision,
        });
    }
    w.at(HOUR);
    assert_eq!(w.log.len(), told, "{:?}", w.log);
}

#[test]
fn n36_without_a_phone_every_console_shows_what_needs_the_person() {
    let mut w = world();
    w.awake = vec!["desk", "laptop"];
    w.present("desk", HOUR, &[]).present("laptop", 0, &[]);
    w.waits("a", &["q1"]).at(HOUR);
    assert_eq!(w.rings(), [(2 * SECOND, "laptop", Kind::NeedsYou)]);
    assert!(w.last_shown().2);
    assert_eq!(w.state.notices().len(), 1, "until it is settled");
}

/// N28: a device on which everything is off is not asked, and one that only
/// takes what needs the person not for what is done.
#[test]
fn n28_a_device_is_asked_for_what_it_shows() {
    let only = Shows {
        only_needs_you: true,
        ..Shows::default()
    };
    let mut w = with_phone(PhoneChoice::All);
    w.awake = vec!["off", "only"];
    w.present_as("only", 30 * SECOND, &[], only)
        .present_as("off", 0, &[], SILENT)
        .waits("a", &["q1"])
        .ended("b", Kind::Done)
        .at(10 * SECOND);
    assert_eq!(w.rings(), [(2 * SECOND, "only", Kind::NeedsYou)]);
    assert_eq!(w.phoned(), [(4 * SECOND, Op::Send)]);
}
