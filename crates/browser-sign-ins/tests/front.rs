mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;

use common::{ChromiumCookie, Computer, Keys, bound, chromium_database, lock};
use iii_browser_sign_ins::front::{Ended, Target, Terminal, run};
use iii_browser_sign_ins::{Arrived, Cookie, Destination, KeyError, Os, PutError};

/// A person who types these lines, then closes the terminal.
struct Person {
    answers: VecDeque<&'static str>,
    screen: String,
    /// Done before the answer with this many left is given.
    before: Option<(usize, Box<dyn FnMut()>)>,
}

impl Person {
    fn typing(answers: &[&'static str]) -> Self {
        Self {
            answers: answers.iter().copied().collect(),
            screen: String::new(),
            before: None,
        }
    }
}

impl Terminal for Person {
    fn say(&mut self, text: &str) -> io::Result<()> {
        self.screen.push_str(text);
        self.screen.push('\n');
        Ok(())
    }

    fn ask(&mut self, question: &str) -> io::Result<Option<String>> {
        if let Some((left, action)) = &mut self.before
            && *left == self.answers.len()
        {
            action();
        }
        let answer = self.answers.pop_front();
        self.screen.push_str(question);
        self.screen.push_str(answer.unwrap_or("(closed)"));
        self.screen.push('\n');
        Ok(answer.map(|answer| format!("{answer}\n")))
    }
}

/// Keeps what it gets and answers as told.
struct Double {
    got: RefCell<Vec<(String, Vec<Cookie>)>>,
    answer: Result<Vec<Arrived>, PutError>,
}

impl Double {
    fn answering(answer: Result<Vec<Arrived>, PutError>) -> Self {
        Self {
            got: RefCell::default(),
            answer,
        }
    }
}

impl Destination for Double {
    async fn put(&self, profile: &str, cookies: Vec<Cookie>) -> Result<Vec<Arrived>, PutError> {
        self.got.borrow_mut().push((profile.to_string(), cookies));
        self.answer.clone()
    }
}

fn arrived(site: &str, arrived: usize, refused: usize) -> Arrived {
    Arrived {
        site: site.to_string(),
        arrived,
        refused,
    }
}

/// A Mac with one Chrome profile and three sites: a.example (two cookies, one
/// more in a partition), b.example and c.example.
fn mac() -> Computer {
    let computer = Computer::new(Os::MacOs);
    let locked = |host: &str| lock("v10", "made-up-key", 1003, &bound(host, "made-up-value"));
    let mut partitioned = ChromiumCookie::new("a.example", "made-up-name", locked("a.example"));
    partitioned.partition = "https://b.example";
    let file = "Library/Application Support/Google/Chrome/Default/Network/Cookies";
    chromium_database(
        &computer.path(file),
        24,
        &[
            ChromiumCookie::new("a.example", "made-up-name", locked("a.example")),
            ChromiumCookie::new(".a.example", "made-up-name", locked(".a.example")),
            partitioned,
            ChromiumCookie::new("b.example", "made-up-name", locked("b.example")),
            ChromiumCookie::new("c.example", "made-up-name", locked("c.example")),
        ],
    );
    computer
}

fn copy(person: &mut Person, computer: &Computer, keys: &Keys, to: Option<&Double>) -> Ended {
    let target = Target {
        machine: "made-up-server".to_string(),
        profile: "Work".to_string(),
    };
    let ended = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(run(
            person,
            &computer.host,
            keys,
            to.map(|to| (&target, to)),
        ))
        .unwrap();
    computer.assert_nothing_left();
    for secret in ["made-up-name", "made-up-value", "made-up-key"] {
        assert!(!person.screen.contains(secret), "{}", person.screen);
    }
    ended
}

#[test]
fn only_the_picked_sites_are_sent_after_a_yes() {
    let computer = mac();
    let keys = Keys::with(Ok("made-up-key"));
    let to = Double::answering(Ok(vec![
        arrived("a.example", 1, 1),
        arrived("c.example", 1, 0),
        arrived("not-picked.example", 9, 0),
    ]));
    let mut person = Person::typing(&["1", "1", "1 3", "", "copy"]);
    assert_eq!(
        copy(&mut person, &computer, &keys, Some(&to)),
        Ended::Copied
    );

    let got = to.got.borrow();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, "Work");
    let mut hosts: Vec<_> = got[0]
        .1
        .iter()
        .map(|c| (c.host.as_str(), c.host_only))
        .collect();
    hosts.sort_unstable();
    assert_eq!(
        hosts,
        [
            ("a.example", false),
            ("a.example", true),
            ("c.example", true)
        ]
    );

    let screen = &person.screen;
    assert!(screen.contains("[ ] 1. a.example: 2 cookies, and 1 that can't be copied"));
    assert!(screen.contains("these 2 sites are copied to made-up-server, into the profile Work"));
    assert!(screen.contains("Agents that may use this profile are signed in there too"));
    assert!(screen.contains("a.example: 1 cookie arrived"));
    assert!(screen.contains("1 valid only inside another site"));
    assert!(screen.contains("1 refused by iii's browser"));
    assert!(screen.contains("c.example: 1 cookie arrived"));
    assert!(!screen.contains("not-picked.example"));
}

#[test]
fn the_question_of_the_keychain_comes_after_its_reason_and_the_yes() {
    let computer = mac();
    let keys = Keys::with(Ok("made-up-key"));
    let to = Double::answering(Ok(vec![arrived("b.example", 1, 0)]));
    let mut person = Person::typing(&["1", "1", "2", "", "copy"]);
    copy(&mut person, &computer, &keys, Some(&to));
    assert_eq!(keys.asked.get(), 1);
    let yes = person.screen.find("stops: copy").unwrap();
    let reason = person.screen.find("Chrome Safe Storage").unwrap();
    assert!(yes < reason);
}

#[test]
fn anything_but_the_word_stops_before_a_cookie_is_read() {
    for last in [Some(""), Some("y"), Some("q"), None] {
        let computer = mac();
        let keys = Keys::with(Ok("made-up-key"));
        let to = Double::answering(Ok(vec![]));
        let mut answers = vec!["1", "1", "1", ""];
        answers.extend(last);
        let mut person = Person::typing(&answers);
        assert_eq!(
            copy(&mut person, &computer, &keys, Some(&to)),
            Ended::Stopped
        );
        assert_eq!(keys.asked.get(), 0);
        assert!(to.got.borrow().is_empty());
        assert!(person.screen.contains("Nothing was copied"));
    }
}

#[test]
fn a_refused_key_copies_nothing_and_says_so() {
    let computer = mac();
    let keys = Keys::with(Err(KeyError::Refused));
    let to = Double::answering(Ok(vec![]));
    let mut person = Person::typing(&["1", "1", "1", "", "copy"]);
    assert_eq!(
        copy(&mut person, &computer, &keys, Some(&to)),
        Ended::Failed
    );
    assert!(to.got.borrow().is_empty());
    assert!(
        person
            .screen
            .contains("The key of its cookies wasn't released. Nothing was copied.")
    );
}

#[test]
fn enter_without_a_site_does_not_go_on() {
    let computer = mac();
    let keys = Keys::none();
    let to = Double::answering(Ok(vec![]));
    // Picked and unpicked again, then Enter: still none.
    let mut person = Person::typing(&["1", "1", "", "2", "2", "", "q"]);
    assert_eq!(
        copy(&mut person, &computer, &keys, Some(&to)),
        Ended::Stopped
    );
    assert_eq!(person.screen.matches("No site is picked yet.").count(), 2);
    assert!(!person.screen.contains("are copied to"));
}

#[test]
fn a_search_keeps_the_numbers() {
    let computer = mac();
    let mut person = Person::typing(&["1", "1", "c.ex", "3", "", "q"]);
    let to = Double::answering(Ok(vec![]));
    copy(&mut person, &computer, &Keys::none(), Some(&to));
    assert!(person.screen.contains("[x] 3. c.example: 1 cookie\n"));
    assert!(
        person
            .screen
            .contains("Your sign-ins for this site are copied")
    );
}

#[cfg(unix)]
#[test]
fn a_running_browser_is_asked_to_quit_and_tried_again() {
    let computer = mac();
    let lock = computer.path("Library/Application Support/Google/Chrome/SingletonLock");
    std::os::unix::fs::symlink("made-up-computer-1", &lock).unwrap();
    let keys = Keys::with(Ok("made-up-key"));
    let to = Double::answering(Ok(vec![arrived("a.example", 2, 0)]));
    let mut person = Person::typing(&["1", "1", "", "", "1", "", "copy"]);
    // Still running at the first try, closed before the second.
    person.before = Some((4, Box::new(move || std::fs::remove_file(&lock).unwrap())));
    assert_eq!(
        copy(&mut person, &computer, &keys, Some(&to)),
        Ended::Copied
    );
    assert_eq!(person.screen.matches("Quit Chrome first").count(), 2);
}

#[test]
fn without_a_destination_it_ends_before_anything_is_read() {
    let computer = mac();
    let keys = Keys::with(Ok("made-up-key"));
    let mut person = Person::typing(&["1", "1", "1", ""]);
    assert_eq!(
        copy(&mut person, &computer, &keys, None),
        Ended::NoDestination
    );
    assert_eq!(keys.asked.get(), 0);
}

#[test]
fn a_connection_that_breaks_off_is_reported_as_that() {
    let computer = mac();
    let keys = Keys::with(Ok("made-up-key"));
    let to = Double::answering(Err(PutError::BrokenOff));
    let mut person = Person::typing(&["1", "1", "1", "", "copy"]);
    assert_eq!(
        copy(&mut person, &computer, &keys, Some(&to)),
        Ended::Failed
    );
    assert!(person.screen.contains("Some cookies may have arrived"));
}

#[test]
fn a_browser_that_cannot_be_read_is_shown_with_the_reason() {
    let computer = Computer::new(Os::Windows);
    computer.write("AppData/Local/Google/Chrome/User Data/Local State", "{}");
    let to = Double::answering(Ok(vec![]));
    let mut person = Person::typing(&[]);
    assert_eq!(
        copy(&mut person, &computer, &Keys::none(), Some(&to)),
        Ended::Stopped
    );
    assert!(
        person
            .screen
            .contains("Chrome can't be read. On Windows it locks its cookies")
    );
}
