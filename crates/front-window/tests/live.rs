//! Both questions on a real Mac. Opt-in and never silently skipped:
//!
//! ```sh
//! cargo test --locked --test live -- --ignored
//! ```
//!
//! It opens TextEdit with a file of its own, and Calculator. The terminal that
//! runs it needs Screen Recording; GitHub's Macs have it.
#![cfg(target_os = "macos")]

use std::process::Command;
use std::time::{Duration, Instant};

use iii_front_window::{Front, No, in_front, look};

/// Longer than anything here takes, also on a slow computer.
const PATIENCE: Duration = Duration::from_secs(90);

/// Open this, and wait until `is_it` is so of the window in front.
fn open(args: &[&str], is_it: impl Fn(&Result<Front, No>) -> bool, never: &[String]) {
    let opened = Command::new("/usr/bin/open").args(args).status().unwrap();
    assert!(opened.success(), "open {args:?}");
    let began = Instant::now();
    loop {
        let found = in_front(never);
        if is_it(&found) {
            return;
        }
        assert!(began.elapsed() < PATIENCE, "{args:?}: {found:?}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
#[ignore = "opens windows on this Mac's own desktop"]
fn a_window_is_found_and_its_picture_taken_while_another_covers_it() {
    let folder = std::env::temp_dir().join(format!("front-window-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Shopping.txt");
    std::fs::write(&file, "Bread and butter\n").unwrap();
    let shopping = |found: &Result<Front, No>| {
        found
            .as_ref()
            .is_ok_and(|w| w.app == "TextEdit" && w.title.contains("Shopping"))
    };
    open(&["-a", "TextEdit", file.to_str().unwrap()], shopping, &[]);
    let note = in_front(&[]).unwrap();
    assert!(note.bounds.width > 100 && note.bounds.height > 100);

    let calculator =
        |found: &Result<Front, No>| found.as_ref().is_ok_and(|w| w.app == "Calculator");
    open(&["-a", "Calculator"], calculator, &[]);
    let front = in_front(&[]).unwrap();
    // The one from before, by its number.
    let seen = look(note.id, &[]).unwrap();
    assert_eq!(
        (&seen.window.app, &seen.window.title),
        (&note.app, &note.title)
    );
    let picture = image::load_from_memory(&seen.picture.bytes).expect("a whole picture");
    let (width, height) = (note.bounds.width, note.bounds.height);
    let same_shape = (picture.width() * height).abs_diff(picture.height() * width);
    assert!(
        same_shape <= 4 * width.max(height),
        "another window's shape"
    );

    // An app that is left out gives neither, nor is the one behind it told.
    let never = vec!["Calculator".to_string()];
    let no = No::Excluded("Calculator".to_string());
    assert_eq!(in_front(&never), Err(no.clone()));
    assert_eq!(look(front.id, &never).unwrap_err(), no);
    assert!(look(note.id, &never).is_ok());
    assert_eq!(look(u32::MAX, &[]).unwrap_err(), No::Window);
    let _ = std::fs::remove_dir_all(&folder);
}
