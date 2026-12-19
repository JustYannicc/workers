//! The inner launcher's test that the CI proof also runs against the launcher before the fix
//! (`src/inner.rs` there with this file added as its `proof` module), to show it failing there.
//! It prints `netns-run-check: <what>` as it reaches the check that decides it, and
//! `netns-run-passed: <name>` at its end.

use std::io::Write;
use std::process::{Command, Stdio};

use super::*;

/// Set in the copy of this test binary the test runs: it names itself and says what it got.
const CHILD: &str = "NETNS_RUN_PROOF_NAME_CHILD";
const NAME: &str = "a_binary_replaced_since_it_started_keeps_its_name";

#[test]
fn a_binary_replaced_since_it_started_keeps_its_name() {
    if std::env::var_os(CHILD).is_some() {
        // The copy: once its file is gone (the parent says so on standard input), it names
        // itself, as the inner launcher does, and reads the name back.
        let mut go = String::new();
        std::io::stdin().read_line(&mut go).unwrap();
        name_after_binary();
        let comm = std::fs::read_to_string("/proc/thread-self/comm").unwrap();
        println!("comm={}", comm.trim_end_matches('\n'));
        return;
    }
    let dir = std::env::temp_dir().join(format!("netns-run-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join("tailscale");
    // Copied by `cp`, in a process of its own: a descriptor writing the copy, open in this
    // process, would be inherited by any fork another test makes meanwhile (one of them keeps
    // its forked child for 40 s), and the copy could not be run while it lives (ETXTBSY).
    let copied = Command::new("cp")
        .arg(std::env::current_exe().unwrap())
        .arg(&copy)
        .status()
        .unwrap();
    assert!(copied.success(), "cp: {copied}");
    let mut child = Command::new(&copy)
        .args([&format!("inner::proof::{NAME}"), "--exact", "--nocapture"])
        .env(CHILD, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", copy.display()));
    // Gone while it runs: its /proc/self/exe now reads `<path> (deleted)`.
    std::fs::remove_file(&copy).unwrap();
    writeln!(child.stdin.take().unwrap(), "go").unwrap();
    let output = child.wait_with_output().unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    let comm = printed
        .lines()
        .find_map(|line| line.strip_prefix("comm="))
        .unwrap_or_else(|| panic!("the copy said no name: {printed}"));
    println!("netns-run-check: deleted-name");
    assert_eq!(
        comm, "tailscale",
        "the name of a binary replaced since it started"
    );
    std::fs::remove_dir_all(&dir).unwrap();
    println!("netns-run-passed: {NAME}");
}
